//! The Epic side of the cross-store census (92.2-21, HANDOFF [92-21] and [92-23]): the library entries the mirror carries,
//! read as [`CensusGame`]s. `getListOfGames` is `Array.from(library.values())`, so an installed game carries its
//! `install_path` on `install` (the store's installed list put it there when the install completed); an install in
//! progress has no folder yet and is outside the census, as in the TypeScript. The records of legendary's `installed.json`
//! are read at check time too: the in-memory library is loaded by an async boot task. An `installed.json` that cannot be read
//! makes the list unreadable.

use std::path::Path;

use gamelib_safety::census::{with_installed_records, CensusGame, CensusSource};
use gamelib_store::json::Json;
use serde_json::json;

use crate::ctx::LegendaryCtx;
use crate::disk::read_json;
use crate::library::games_list;

/// The runner key every Epic census key starts with.
pub const RUNNER: &str = "legendary";

/// The census view of a list of library entries, or the first malformed entry's `Err`.
pub fn census_games(entries: &[Json]) -> Result<Vec<CensusGame>, String> {
    let values: Vec<_> = entries.iter().map(Json::to_value).collect();
    CensusGame::from_entries(RUNNER, &values)
}

/// The census view of the records of `installed.json` at `path` (`{ "<app>": { install_path, title, .. } }`): none when there
/// is no file, `Err` when it cannot be read or is not an object.
fn installed_games(path: &Path) -> Result<Vec<CensusGame>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let Ok(Json::Obj(records)) = read_json(path) else {
        return Err(format!("{RUNNER}: installed.json cannot be read"));
    };
    records
        .iter()
        .map(|(app_name, record)| {
            let record = record.to_value();
            CensusGame::from_entry(
                RUNNER,
                &json!({
                    "app_name": app_name,
                    "title": record.get("title"),
                    "is_installed": true,
                    "install": { "install_path": record.get("install_path") },
                }),
            )
        })
        .collect()
}

/// The Epic library as a census source. Borrows the context; reads the state under its lock and keeps nothing.
pub struct LegendaryCensus<'a>(pub &'a LegendaryCtx);

impl CensusSource for LegendaryCensus<'_> {
    fn runner(&self) -> &str {
        RUNNER
    }

    fn games(&self) -> Result<Vec<CensusGame>, String> {
        Ok(with_installed_records(
            census_games(&games_list(self.0))?,
            installed_games(&self.0.paths.installed_json)?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_safety::census::source_known_installs;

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
        let known = source_known_installs(&source, None).unwrap();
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
