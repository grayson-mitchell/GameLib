//! The install op's two pure derivations (95.2-03), each held to vectors recorded from the live
//! TypeScript (`tests/fixtures/install_root/vectors.json`, `golden_install_root.rs`).

use std::path::{Component, Path, PathBuf};

use gamelib_steaminstall::bridge_facts::bottle_steamapps_dir;

use crate::drm_stamp::Wrapper;
use crate::verdict::BridgeMode;
use crate::walk::lexical_resolve;

/// `resolveBridgeGameInstallRoot` (with the bottle override, the install's call shape): the game's own
/// install root, `<bottle steamapps>/common/<first segment>`, from the resolved launch exe.
///
/// Containment is lexical and component by component, never a text prefix: a sibling bottle whose name
/// extends this one (`GameLibSteamBridge-1234` against `-12345`) is not inside it. `None` when `exe` is
/// not under the bottle's `common/`, is `common/` itself, or escapes it with `..`.
///
/// A relative `exe` answers `None`. The TypeScript resolved it against the sidecar's working directory,
/// which the Rust has no business reading (a documented delta, never a todo): the resolved launch exe is
/// always built from the bottle's own `common` root, so it is absolute.
pub fn resolve_bridge_game_install_root(
    user_home: &Path,
    bottle_name: &str,
    exe: &Path,
) -> Option<PathBuf> {
    // `has_root`, not `is_absolute`: a macOS path, on whatever host runs this (99-24). The two agree on macOS.
    if !exe.has_root() {
        return None;
    }
    let common_root = lexical_resolve(&bottle_steamapps_dir(user_home, bottle_name).join("common"));
    let resolved = lexical_resolve(exe);
    let rel = resolved.strip_prefix(&common_root).ok()?;
    match rel.components().next() {
        Some(Component::Normal(segment)) => Some(common_root.join(segment)),
        _ => None,
    }
}

/// `resolveBridgeMode`: `steamclient-layer` only for a SteamStub wrapper with no CEG markers, `tcp` for
/// everything else. `None` is `undefined` (the exe did not read or parse) and stays on the TCP path; a
/// CEG exe is `tcp` too, which the launch's CEG refusal still stops. Never a bottled-Steam route (D-13).
pub fn resolve_bridge_mode(wrapper: Option<Wrapper>, ceg_markers: &[String]) -> BridgeMode {
    if wrapper != Some(Wrapper::Steamstub) || !ceg_markers.is_empty() {
        return BridgeMode::Tcp;
    }
    BridgeMode::SteamclientLayer
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "/home/u";
    const BOTTLE: &str = "GameLibSteamBridge-1234";

    fn common(bottle: &str) -> PathBuf {
        bottle_steamapps_dir(Path::new(HOME), bottle).join("common")
    }

    #[test]
    fn the_first_segment_under_common_is_the_root() {
        let exe = common(BOTTLE).join("Game").join("bin").join("g.exe");
        assert_eq!(
            resolve_bridge_game_install_root(Path::new(HOME), BOTTLE, &exe),
            Some(common(BOTTLE).join("Game"))
        );
    }

    #[test]
    fn a_sibling_bottle_that_extends_the_name_is_not_contained() {
        let exe = common("GameLibSteamBridge-12345")
            .join("Game")
            .join("g.exe");
        assert_eq!(
            resolve_bridge_game_install_root(Path::new(HOME), BOTTLE, &exe),
            None
        );
    }

    #[test]
    fn only_a_steamstub_wrapper_with_no_ceg_markers_routes_to_the_layer() {
        let none: Vec<String> = Vec::new();
        let marker = vec!["m".to_string()];
        assert_eq!(
            resolve_bridge_mode(Some(Wrapper::Steamstub), &none),
            BridgeMode::SteamclientLayer
        );
        assert_eq!(
            resolve_bridge_mode(Some(Wrapper::Steamstub), &marker),
            BridgeMode::Tcp
        );
        assert_eq!(
            resolve_bridge_mode(Some(Wrapper::None), &none),
            BridgeMode::Tcp
        );
        assert_eq!(resolve_bridge_mode(None, &none), BridgeMode::Tcp);
    }

    #[test]
    fn common_itself_dotdot_and_a_relative_exe_answer_none() {
        let home = Path::new(HOME);
        assert_eq!(
            resolve_bridge_game_install_root(home, BOTTLE, &common(BOTTLE)),
            None
        );
        let escaping = common(BOTTLE).join("..").join("g.exe");
        assert_eq!(
            resolve_bridge_game_install_root(home, BOTTLE, &escaping),
            None
        );
        assert_eq!(
            resolve_bridge_game_install_root(home, BOTTLE, Path::new("Game/g.exe")),
            None
        );
    }
}
