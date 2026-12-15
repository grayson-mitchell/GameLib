//! Bridge-bottle facts (90.1-09): the per-game bridge bottle name, whether a bottle is ready, where its
//! Windows Steam keeps `steamapps`, and which bottle an existing bridge install lives in. The Rust port
//! of `steam/bridgeBottle.ts` (`bridgeBottleNameFor`, `isBridgeBottleReady`, `findBridgeInstallBottle`)
//! and the `steam/bottle.ts` and `enginewine/twin.ts` helpers they stand on.
//!
//! Pure file-system facts over the user's home (`InstallPaths.home`): nothing here spawns, writes or
//! asks the TypeScript anything (A5). Shared by 90.1 and 90.2 (D-05).

use std::path::{Path, PathBuf};

use crate::select::js;

/// The per-game bridge bottle name prefix (`DEFAULT_BRIDGE_BOTTLE_NAME`): a title's bottle is
/// `<this>-<appId>`. It is not a bottle anything is looked up in; the shared bottle of that bare
/// name is retired and never an install bottle.
pub const DEFAULT_BRIDGE_BOTTLE_NAME: &str = "GameLibSteamBridge";

/// Where CrossOver keeps its bottles, under the home directory.
const BOTTLES_DIR: [&str; 4] = ["Library", "Application Support", "CrossOver", "Bottles"];

/// The two Windows Steam roots a bottle can hold, in probe order (GAP-17-PFX86-PATH).
const STEAM_ROOT_SEGMENTS: [[&str; 2]; 2] =
    [["Program Files (x86)", "Steam"], ["Program Files", "Steam"]];

/// `bridgeBottleNameFor`: the per-game bottle name for a numeric app id, `None` for any other app id
/// (never a name built from untrusted input, T-03-01).
pub fn bridge_bottle_name_for(app_id: &str) -> Option<String> {
    js::is_digits(app_id).then(|| format!("{DEFAULT_BRIDGE_BOTTLE_NAME}-{app_id}"))
}

/// `sanitizeBottleName`: the trimmed name, or `None` when it is blank or holds a separator, `..` or a
/// NUL (T-17-01).
pub fn sanitize_bottle_name(name: &str) -> Option<&str> {
    let trimmed = js::trim(name);
    if trimmed.is_empty() || trimmed.contains(['/', '\\', '\0']) || trimmed.contains("..") {
        return None;
    }
    Some(trimmed)
}

/// `getBottleDir`: `<home>/Library/Application Support/CrossOver/Bottles/<name>`. The name is used as
/// given: callers that take it from outside pass [`sanitize_bottle_name`] first.
pub fn bottle_dir(home: &Path, bottle_name: &str) -> PathBuf {
    BOTTLES_DIR
        .iter()
        .fold(home.to_path_buf(), |path, part| path.join(part))
        .join(bottle_name)
}

/// `isBridgeBottleReady` (`isBottleProvisioned`): the bottle was created, i.e. its `cxbottle.conf`
/// exists. The bridge bottle never holds a bottled Steam client, so this is the whole signal. A name
/// [`sanitize_bottle_name`] would change is never ready, so no traversal or padded name reaches a path.
pub fn is_bridge_bottle_ready(home: &Path, bottle_name: &str) -> bool {
    if sanitize_bottle_name(bottle_name) != Some(bottle_name) {
        return false;
    }
    bottle_dir(home, bottle_name).join("cxbottle.conf").exists()
}

/// `resolveBottleSteamRoot`: the bottle's Windows Steam root, the first candidate holding `steam.exe`,
/// else the first that exists, else `Program Files (x86)/Steam`.
pub fn bottle_steam_root(home: &Path, bottle_name: &str) -> PathBuf {
    let drive_c = bottle_dir(home, bottle_name).join("drive_c");
    let candidates: Vec<PathBuf> = STEAM_ROOT_SEGMENTS
        .iter()
        .map(|segments| segments.iter().fold(drive_c.clone(), |p, s| p.join(s)))
        .collect();
    if let Some(by_exe) = candidates
        .iter()
        .find(|root| root.join("steam.exe").exists())
    {
        return by_exe.clone();
    }
    if let Some(by_dir) = candidates.iter().find(|root| root.exists()) {
        return by_dir.clone();
    }
    candidates[0].clone()
}

/// `getBottleSteamappsDir`: the bottle's own `steamapps`, distinct from the native Steam root's.
pub fn bottle_steamapps_dir(home: &Path, bottle_name: &str) -> PathBuf {
    bottle_steam_root(home, bottle_name).join("steamapps")
}

/// Whether `bottle_name` is ready and its `steamapps` holds `appmanifest_<app_id>.acf`.
fn holds_manifest(home: &Path, bottle_name: &str, app_id: &str) -> bool {
    is_bridge_bottle_ready(home, bottle_name)
        && bottle_steamapps_dir(home, bottle_name)
            .join(format!("appmanifest_{app_id}.acf"))
            .exists()
}

/// `findBridgeInstallBottle`: where an existing bridge install of `app_id` lives. The per-game bottle
/// when it is ready and holds the app's manifest, else `None` (nothing installed through the bridge,
/// including a game never installed). The retired shared `GameLibSteamBridge` bottle is never
/// answered, even when it holds the manifest (G-95-3). A non-numeric app id is always `None`.
pub fn find_bridge_install_bottle(home: &Path, app_id: &str) -> Option<String> {
    let per_game = bridge_bottle_name_for(app_id)?;
    holds_manifest(home, &per_game, app_id).then_some(per_game)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Creates a ready bottle, with the app's manifest in its `steamapps` when `manifest_for` is set.
    fn seed_bottle(home: &Path, bottle: &str, manifest_for: Option<&str>) {
        fs::create_dir_all(bottle_dir(home, bottle)).unwrap();
        fs::write(bottle_dir(home, bottle).join("cxbottle.conf"), "").unwrap();
        if let Some(app_id) = manifest_for {
            let steamapps = bottle_steamapps_dir(home, bottle);
            fs::create_dir_all(&steamapps).unwrap();
            fs::write(steamapps.join(format!("appmanifest_{app_id}.acf")), "").unwrap();
        }
    }

    #[test]
    fn the_shared_bottle_is_never_an_install_bottle() {
        let home = tempfile::tempdir().unwrap();
        seed_bottle(home.path(), "GameLibSteamBridge-440", None);
        seed_bottle(home.path(), "GameLibSteamBridge", Some("440"));
        assert_eq!(find_bridge_install_bottle(home.path(), "440"), None);
    }

    #[test]
    fn the_per_game_bottle_holding_the_manifest_is_found() {
        let home = tempfile::tempdir().unwrap();
        seed_bottle(home.path(), "GameLibSteamBridge-440", Some("440"));
        seed_bottle(home.path(), "GameLibSteamBridge", Some("440"));
        assert_eq!(
            find_bridge_install_bottle(home.path(), "440").as_deref(),
            Some("GameLibSteamBridge-440")
        );
    }
}
