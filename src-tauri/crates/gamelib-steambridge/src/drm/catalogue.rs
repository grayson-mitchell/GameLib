//! The `lsteamclient` component catalogue (`steamclientLayerCatalogue.ts`, Phase 56 D-18, Phase 97.1-03): the release an
//! allowlisted CrossOver build's component is published on, its archive's size and sha256, and the six files it unpacks
//! to, each fixed by size and sha256.
//!
//! The one file both languages read is `src/common/steamclientLayerCatalogue.json`: the TypeScript module wraps it, this
//! module compiles it in (the shape `gamelib-knownfix`'s overlay catalogue uses), and the jest test
//! `steamclientLayerCatalogue.test.ts` proves the TypeScript view equals the file field for field. The catalogue keeps
//! shipping in the signed app (D-09): the pins are the trust anchor of the component download, never fetched, and
//! nothing a profile or a game carries can name a URL or a hash.
//!
//! A parse failure is an error, never an empty catalogue, and an unknown member or licence is a parse failure
//! (`deny_unknown_fields`): a hand-edit that drifts from the shape fails the build's tests, not a launch.

use std::sync::OnceLock;

use serde::Deserialize;

const CATALOGUE_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../src/common/steamclientLayerCatalogue.json"
));

/// What the component runs on.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SteamclientLayerPlatform {
    pub os: String,
    pub arch: String,
    pub wine: String,
}

/// The GitHub release the archive is published on.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SteamclientLayerRelease {
    pub repo: String,
    pub tag: String,
    pub asset: String,
}

/// The licence a member of the archive is shipped under (`SteamclientLayerFileLicence`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum SteamclientLayerLicence {
    #[serde(rename = "Steamworks-SDK-License")]
    SteamworksSdk,
    #[serde(rename = "GPL-3.0")]
    Gpl3,
    #[serde(rename = "BSD-3-Clause")]
    Bsd3Clause,
    #[serde(rename = "licence-text")]
    LicenceText,
}

/// One file the archive unpacks to, fixed by size and sha256.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SteamclientLayerFile {
    pub path: String,
    pub sha256: String,
    pub size: u64,
    pub licence: SteamclientLayerLicence,
}

/// One pinned component: one per allowlisted CrossOver build.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SteamclientLayerEntry {
    pub id: String,
    pub crossover_build: String,
    pub platform: SteamclientLayerPlatform,
    pub release: SteamclientLayerRelease,
    pub archive_sha256: String,
    pub archive_size: u64,
    pub files: Vec<SteamclientLayerFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalogue {
    entries: Vec<SteamclientLayerEntry>,
}

/// The catalogue's entries, parsed once. `Err` is a fixed word: the file's text never reaches it.
fn entries() -> Result<&'static [SteamclientLayerEntry], &'static str> {
    static CATALOGUE: OnceLock<Result<Catalogue, &'static str>> = OnceLock::new();
    CATALOGUE
        .get_or_init(|| match serde_json::from_str::<Catalogue>(CATALOGUE_JSON) {
            Ok(parsed) if !parsed.entries.is_empty() => Ok(parsed),
            _ => Err("steamclient-layer-catalogue:corrupt-table"),
        })
        .as_ref()
        .map(|catalogue| catalogue.entries.as_slice())
        .map_err(|e| *e)
}

/// `lookupSteamclientLayer`: the entry pinned for a CrossOver build, or `None`. An exact match: a prefix, a different
/// case or a build with a space misses, and so does a build the catalogue does not pin.
pub fn lookup(crossover_build: &str) -> Option<&'static SteamclientLayerEntry> {
    entries()
        .ok()?
        .iter()
        .find(|entry| entry.crossover_build == crossover_build)
}

/// `steamclientLayerArchiveUrl`: the archive's download URL.
pub fn archive_url(entry: &SteamclientLayerEntry) -> String {
    let SteamclientLayerRelease { repo, tag, asset } = &entry.release;
    format!("https://github.com/{repo}/releases/download/{tag}/{asset}")
}

/// `steamclientLayerReleasePageUrl`: the release's page, where the component's licence notices are.
pub fn release_page_url(entry: &SteamclientLayerEntry) -> String {
    let SteamclientLayerRelease { repo, tag, .. } = &entry.release;
    format!("https://github.com/{repo}/releases/tag/{tag}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drm::mode::is_crossover_build;
    use crate::drm::paths::steamclient_layer_component_id;

    const BUILD: &str = "26.3.0.39832";

    #[test]
    fn the_pinned_build_answers_its_entry() {
        let entry = lookup(BUILD).expect("the 26.3.0.39832 build is pinned");
        assert_eq!(entry.id, "steamclient-layer-cx26.3.0.39832");
        assert_eq!(
            entry.release.asset,
            "steamclient-layer-cx26.3.0.39832-p58c.tar.gz"
        );
        assert_eq!(entry.archive_size, 5_381_345);
        assert_eq!(
            entry.archive_sha256,
            "330076c412724b37712da42ea86dadf1990a02476dba83844273c80760ed8a78"
        );
        assert_eq!(entry.files.len(), 6);
        let lsteamclient = entry
            .files
            .iter()
            .find(|f| f.path == "lsteamclient.dll")
            .expect("the component library");
        assert_eq!(lsteamclient.size, 33_966_931);
        assert_eq!(lsteamclient.licence, SteamclientLayerLicence::SteamworksSdk);
        assert_eq!(
            archive_url(entry),
            "https://github.com/grayson-mitchell/GameLib/releases/download/steamclient-layer-cx26.3.0.39832/steamclient-layer-cx26.3.0.39832-p58c.tar.gz"
        );
        assert_eq!(
            release_page_url(entry),
            "https://github.com/grayson-mitchell/GameLib/releases/tag/steamclient-layer-cx26.3.0.39832"
        );
    }

    #[test]
    fn an_unknown_or_inexact_build_has_no_entry() {
        for build in [
            "",
            "26.4.0.1",
            "26.3.0",
            "26.3.0.39832 ",
            "26.3.0.39832\n",
            "__proto__",
        ] {
            assert!(lookup(build).is_none(), "{build:?}");
        }
    }

    #[test]
    fn every_entry_is_consistent_with_its_build() {
        for entry in entries().expect("the catalogue parses") {
            assert!(is_crossover_build(&entry.crossover_build));
            assert_eq!(
                steamclient_layer_component_id(&entry.crossover_build).as_deref(),
                Some(entry.id.as_str())
            );
            assert_eq!(entry.release.tag, entry.id);
            assert_eq!(entry.files.len(), 6);
            // The members are in byte order, and the detour is named for the build it patches.
            let paths: Vec<&str> = entry.files.iter().map(|f| f.path.as_str()).collect();
            let mut sorted = paths.clone();
            sorted.sort_unstable();
            assert_eq!(paths, sorted);
            assert!(paths.contains(&format!("detour-cx{}.bin", entry.crossover_build).as_str()));
            for file in &entry.files {
                assert_eq!(file.sha256.len(), 64, "{}", file.path);
                assert!(file
                    .sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
            }
        }
    }

    #[test]
    fn an_unknown_member_is_a_parse_failure() {
        let with_extra =
            CATALOGUE_JSON.replacen("\"archiveSize\"", "\"extra\": 1, \"archiveSize\"", 1);
        assert!(serde_json::from_str::<Catalogue>(&with_extra).is_err());
        assert!(serde_json::from_str::<Catalogue>(CATALOGUE_JSON).is_ok());
    }
}
