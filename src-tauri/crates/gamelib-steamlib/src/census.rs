//! The Steam side of the cross-store census (92.2-21, HANDOFF [92-21] and [92-23]): the owner's entries, read as
//! [`CensusGame`]s. An installed entry names `install.install_path`. An entry that is not installed still counts while a
//! native install is in progress (IN-04): Steam's installer writes into `steamapps/common/<installdir>` long before the entry
//! is `is_installed`, and the resume breadcrumb on `install` (`steamResumeTargetSteamappsDir` and `steamResumeInstalldir`, or
//! `install_path` when `steamResumePending`) names that folder. A stale `install_path` on an entry with no in-progress marker
//! does not count. `gamelib_safety::census` decides which; this module only reads the entries.

use gamelib_safety::census::{CensusGame, CensusSource};
use gamelib_store::json::Json;

use crate::owner::Owner;

/// The runner key every Steam census key starts with.
pub const RUNNER: &str = "steam";

/// The census view of a list of library entries, or the first malformed entry's `Err`.
pub fn census_games(entries: &[Json]) -> Result<Vec<CensusGame>, String> {
    let values: Vec<_> = entries.iter().map(Json::to_value).collect();
    CensusGame::from_entries(RUNNER, &values)
}

/// The Steam library as a census source. Borrows the owner; copies the entries under its lock and keeps nothing.
pub struct SteamCensus<'a>(pub &'a Owner);

impl CensusSource for SteamCensus<'_> {
    fn runner(&self) -> &str {
        RUNNER
    }

    fn games(&self) -> Result<Vec<CensusGame>, String> {
        census_games(&self.0.entries())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_safety::census::source_known_installs;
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

    fn known_of(entries: Vec<serde_json::Value>) -> Vec<(String, String)> {
        let entries: Vec<Json> = entries.into_iter().map(Json::from).collect();
        let source = Listed(census_games(&entries).unwrap());
        source_known_installs(&source, None)
            .unwrap()
            .into_iter()
            .map(|k| (k.key, k.path))
            .collect()
    }

    #[test]
    fn an_installed_entry_is_known_and_a_not_installed_entry_is_not() {
        let known = known_of(vec![
            json!({"app_name": "730", "is_installed": true,
                   "install": {"install_path": "/g/steam/730"}}),
            json!({"app_name": "owned", "is_installed": false, "install": {}}),
            json!({"app_name": "732", "is_installed": false,
                   "install": {"install_path": "/g/stale"}}),
        ]);
        assert_eq!(
            known,
            vec![("steam:730".to_string(), "/g/steam/730".to_string())]
        );
    }

    #[test]
    fn the_resume_breadcrumb_names_the_in_progress_folder() {
        let known = known_of(vec![
            json!({"app_name": "730", "is_installed": false, "install": {
                "steamResumePending": true,
                "steamResumeTargetSteamappsDir": "/lib/steamapps",
                "steamResumeInstalldir": "Half Game"}}),
            json!({"app_name": "731", "is_installed": false, "install": {
                "steamResumePending": true, "install_path": "/g/steam/731"}}),
        ]);
        assert_eq!(
            known,
            vec![
                // Joined as `path.join` does on the host, so the separators are the host's. The other entry's
                // recorded `install_path` is passed on as it is.
                (
                    "steam:730".to_string(),
                    "/lib/steamapps/common/Half Game".replace('/', std::path::MAIN_SEPARATOR_STR)
                ),
                ("steam:731".to_string(), "/g/steam/731".to_string()),
            ]
        );
    }

    #[test]
    fn an_entry_with_no_app_name_makes_the_list_unreadable() {
        let entries = vec![Json::from(json!({"is_installed": true}))];
        assert!(census_games(&entries).is_err());
    }
}
