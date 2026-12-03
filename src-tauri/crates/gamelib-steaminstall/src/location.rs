//! The install target and installdir rules (90.1-09): the Rust port of `steam/installLocation.ts`,
//! `steam/acfInstalldir.ts` and `steam/acfInstalledDepots.ts`. Steam files are read through
//! `gamelib-steamfiles`.

use std::path::Path;

use gamelib_steamfiles::acf;
use serde::{Deserialize, Serialize};

use crate::select::js;

/// `/^\d{1,20}$/`: an id or size the ACF reader keeps.
fn is_acf_id(s: &str) -> bool {
    (1..=20).contains(&s.len()) && js::is_digits(s)
}

/// One installed depot of an ACF (`AcfInstalledDepot`). Every value is an exact digit string.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcfInstalledDepot {
    pub depot_id: String,
    pub manifest: String,
    pub size: String,
    /// The DLC app that owns this depot, when the ACF records one (never `0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dlc_app_id: Option<String>,
}

/// `readAcfInstalledDepots`' answer: the buildid and installed depots of one app's ACF.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcfInstalledDepots {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buildid: Option<String>,
    pub installed_depots: Vec<AcfInstalledDepot>,
}

/// The ACF path of `app_id` in `steamapps_dir` (`join(steamappsDir, appmanifest_<id>.acf)`).
fn acf_path(steamapps_dir: &Path, app_id: &str) -> std::path::PathBuf {
    steamapps_dir.join(format!("appmanifest_{app_id}.acf"))
}

/// `readAcfInstalledDepots`: `None` when the app id is not numeric or the ACF does not exist. A depot
/// whose id or manifest gid is not a digit string is skipped (WR-05); a size that is not one reads
/// `"0"`. An ACF that exists but does not parse answers no buildid and no depots, not `None` (as the
/// TypeScript does; a D-18 quirk).
pub fn read_acf_installed_depots(steamapps_dir: &Path, app_id: &str) -> Option<AcfInstalledDepots> {
    if !js::is_digits(app_id) {
        return None;
    }
    let read = acf::read_acf(&acf_path(steamapps_dir, app_id));
    if !read.exists {
        return None;
    }
    let record = read.record;
    let buildid = record
        .as_ref()
        .and_then(|r| r.buildid.clone())
        .filter(|b| is_acf_id(b));
    let installed_depots = record
        .map(|r| r.installed_depots)
        .unwrap_or_default()
        .into_iter()
        .filter(|d| is_acf_id(&d.depot_id) && is_acf_id(&d.manifest))
        .map(|d| AcfInstalledDepot {
            size: if is_acf_id(&d.size) {
                d.size
            } else {
                "0".to_string()
            },
            dlc_app_id: d.dlc_app_id.filter(|dlc| is_acf_id(dlc) && dlc != "0"),
            depot_id: d.depot_id,
            manifest: d.manifest,
        })
        .collect();
    Some(AcfInstalledDepots {
        buildid,
        installed_depots,
    })
}
