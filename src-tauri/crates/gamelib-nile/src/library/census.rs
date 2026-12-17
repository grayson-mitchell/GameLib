//! The Amazon side of the cross-store census (92.2-21, HANDOFF [92-21] and [92-23]): the library entries of 92.2-17's
//! [`LibraryState`](super::LibraryState), each carrying `install` and `is_installed` from `installed.json` (nile's
//! `nileInstallFields`), read as [`CensusGame`]s, plus the records of `installed.json` itself, read at check time: the
//! entries are loaded by an async boot task and not at all while `library.json` is unreadable. An `installed.json` that
//! cannot be read makes the list unreadable. An install in progress has no record yet and is outside the census,
//! as in the TypeScript.

use std::path::Path;

use gamelib_safety::census::{with_installed_records, CensusGame, CensusSource};
use gamelib_store::json::Json;
use serde_json::json;

use super::entries;
use super::load::{read_installed_file, InstalledFile};
use crate::ctx::NileCtx;

/// The runner key every Amazon census key starts with.
pub const RUNNER: &str = "nile";

/// The census view of a list of library entries, or the first malformed entry's `Err`.
pub fn census_games(entries: &[Json]) -> Result<Vec<CensusGame>, String> {
    let values: Vec<_> = entries.iter().map(Json::to_value).collect();
    CensusGame::from_entries(RUNNER, &values)
}

/// The census view of the records of `installed.json` at `path`: none when there is no file, `Err` when it cannot be read or
/// holds a record that cannot be placed.
fn installed_games(path: &Path) -> Result<Vec<CensusGame>, String> {
    let records = match read_installed_file(path) {
        InstalledFile::Missing => return Ok(Vec::new()),
        InstalledFile::Corrupt => return Err(format!("{RUNNER}: installed.json cannot be read")),
        InstalledFile::Records(records) => records,
    };
    records
        .iter()
        .map(|record| {
            let record = record.to_value();
            CensusGame::from_entry(
                RUNNER,
                &json!({
                    "app_name": record.get("id"),
                    "is_installed": true,
                    "install": { "install_path": record.get("path") },
                }),
            )
        })
        .collect()
}

/// The Amazon library as a census source. Borrows the context; copies the entries under the library lock and keeps nothing.
pub struct NileCensus<'a>(pub &'a NileCtx);

impl CensusSource for NileCensus<'_> {
    fn runner(&self) -> &str {
        RUNNER
    }

    fn games(&self) -> Result<Vec<CensusGame>, String> {
        Ok(with_installed_records(
            census_games(&entries(self.0))?,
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
            json!({"app_name": "nileA", "is_installed": true,
                   "install": {"install_path": "/g/nileA"}}),
            json!({"app_name": "owned", "is_installed": false, "install": {}}),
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
        assert_eq!(pairs, vec![("nile:nileA", "/g/nileA")]);
    }

    #[test]
    fn an_entry_with_no_app_name_makes_the_list_unreadable() {
        let entries = vec![Json::from(json!({"is_installed": true}))];
        assert!(census_games(&entries).is_err());
    }
}
