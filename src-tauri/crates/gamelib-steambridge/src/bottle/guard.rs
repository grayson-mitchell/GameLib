//! The per-game bottle guard (96.1-02): the Rust port of `guardPerGameBridgeBottleName`.
//!
//! Every lifecycle op on a bottle (stop, remove, provision) names it by app id and passes this chain first, so no
//! other bottle can be reached through it. The order is the TypeScript's, and so are the four answers
//! ([`GuardRefusal::error_text`]):
//!
//! 1. only a numeric app id yields a per-game name at all (`bridge_bottle_name_for`, T-17-04);
//! 2. the name survives the `sanitize_bottle_name` round trip unchanged (T-17-01);
//! 3. it is not protected by any trimmed name the caller sends (CR-01); the shared `GameLibSteam` bottle needs no check
//!    here, because no per-game name can spell it (96.3-06);
//! 4. containment: its directory is exactly one segment under the Bottles root, never above or elsewhere.
//!
//! The chain is pure: it reads no file but the root path it is given and spawns nothing. Inputs are data (D-06): the
//! protected names are the caller's, never read from a store here.
//!
//! Secret hygiene (T-28-04, T-96.1-05): a refusal logs the app id and the bottle name, never a path.

use std::path::{Component, Path};

use gamelib_steaminstall::bridge_facts::{
    bottle_dir, bridge_bottle_name_for, sanitize_bottle_name,
};

/// The shared Steam bottle's default name (`DEFAULT_STEAM_BOTTLE_NAME`): the engine's one definition
/// (`gamelib_engine::bottles::paths::STEAM_BOTTLE_DEFAULT_NAME`, 96.3-06). A per-game op never touches it.
pub use gamelib_engine::bottles::paths::STEAM_BOTTLE_DEFAULT_NAME;

/// The longest app id a refusal line carries, in characters: an app id the wire sent is bounded before it is logged.
const LOGGED_ID_MAX: usize = 64;

/// Why the guard refused. Each variant carries the app id or bottle name it refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuardRefusal {
    /// The app id is not numeric (empty included).
    InvalidAppId(String),
    /// The per-game name did not survive the sanitize round trip.
    UnsafeName(String),
    /// The name is a protected bottle.
    Protected(String),
    /// The name's directory is not exactly one segment under the Bottles root.
    OutsideBottles(String),
}

impl GuardRefusal {
    /// The TypeScript guard's answer text, byte for byte.
    pub fn error_text(&self) -> String {
        match self {
            GuardRefusal::InvalidAppId(id) => format!("Invalid appId: \"{id}\""),
            GuardRefusal::UnsafeName(name) => format!("Invalid bottle name: \"{name}\""),
            GuardRefusal::Protected(name) => {
                format!("Refusing to remove protected bottle \"{name}\".")
            }
            GuardRefusal::OutsideBottles(name) => {
                format!("Refusing to remove \"{name}\": outside the Bottles directory.")
            }
        }
    }
}

/// One refusal line: a fixed reason word, the app id and the bottle name. A wire app id is escaped and bounded.
fn refuse(refusal: GuardRefusal, app_id: &str, name: &str) -> GuardRefusal {
    let id: String = app_id.chars().take(LOGGED_ID_MAX).collect();
    log::error!(
        "Steam {id:?}: bottle guard refused {name:?} ({})",
        reason_word(&refusal)
    );
    refusal
}

fn reason_word(refusal: &GuardRefusal) -> &'static str {
    match refusal {
        GuardRefusal::InvalidAppId(_) => "non-numeric appId",
        GuardRefusal::UnsafeName(_) => "unsafe name",
        GuardRefusal::Protected(_) => "protected bottle",
        GuardRefusal::OutsideBottles(_) => "outside the Bottles root",
    }
}

/// The per-game bottle name for `app_id`, or why the guard refused. `protected_names` are the caller's (the Phase 17
/// stored name, the shared bottle setting); each is trimmed, and a blank one protects nothing. No per-game name can
/// be the shared `GameLibSteam`. `home` roots the Bottles directory the containment check measures against.
pub fn per_game_name(
    app_id: &str,
    protected_names: &[String],
    home: &Path,
) -> Result<String, GuardRefusal> {
    // (1) Only a numeric app id yields a per-game name at all.
    let Some(raw_name) = bridge_bottle_name_for(app_id) else {
        return Err(refuse(
            GuardRefusal::InvalidAppId(app_id.to_string()),
            app_id,
            "",
        ));
    };
    // (2) T-17-01 chokepoint: reject unsafe characters and traversal.
    if sanitize_bottle_name(&raw_name) != Some(raw_name.as_str()) {
        return Err(refuse(
            GuardRefusal::UnsafeName(raw_name.clone()),
            app_id,
            &raw_name,
        ));
    }
    let name = raw_name;
    // (3) Refuse every non-per-game bottle this chain could ever be asked to touch (CR-01).
    // `name` always starts with `GameLibSteamBridge-` (prefix plus ASCII digits), so it is never the shared Steam bottle's.
    if protected_names.iter().any(|p| p.trim() == name) {
        return Err(refuse(GuardRefusal::Protected(name.clone()), app_id, &name));
    }
    // (4) Containment: the bottle directory sits exactly one segment (the name) below the Bottles root.
    if !is_direct_child(home, &name) {
        return Err(refuse(
            GuardRefusal::OutsideBottles(name.clone()),
            app_id,
            &name,
        ));
    }
    Ok(name)
}

/// Whether `bottle_dir(home, name)` is one normal segment, `name` itself, under the Bottles root. Lexical: no
/// file is read.
fn is_direct_child(home: &Path, name: &str) -> bool {
    let mut segments = Path::new(name).components();
    let one_segment = matches!(
        (segments.next(), segments.next()),
        (Some(Component::Normal(_)), None)
    );
    if !one_segment {
        return false;
    }
    let dir = bottle_dir(home, name);
    // The root is whatever the engine's layout puts above any bottle: the parent of a probe name's directory.
    let root = bottle_dir(home, "probe");
    dir.parent() == root.parent() && dir.file_name().is_some_and(|last| last == name)
}

/// The app id a per-game bottle name belongs to, `None` for any name that is not exactly
/// `GameLibSteamBridge-<digits>`: a prefix of another app's name, the shared bottle and a traversal all answer `None`.
pub fn per_game_app_id(name: &str) -> Option<&str> {
    // The id is what follows the last dash; the name must round-trip through the one per-game builder, so a
    // look-alike prefix, the shared bottle and a traversal all answer `None` without naming the bare shared bottle.
    let (_, rest) = name.rsplit_once('-')?;
    (bridge_bottle_name_for(rest).as_deref() == Some(name)).then_some(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> &'static Path {
        Path::new("/Users/u")
    }

    #[test]
    fn a_numeric_app_id_names_its_per_game_bottle() {
        assert_eq!(
            per_game_name("206060", &[], home()),
            Ok("GameLibSteamBridge-206060".to_string())
        );
    }

    #[test]
    fn a_non_numeric_or_empty_app_id_is_invalid_with_the_ts_text() {
        for id in ["abc", "", "12 3", "../x", "12\u{0}"] {
            let refusal = per_game_name(id, &[], home()).unwrap_err();
            assert_eq!(refusal, GuardRefusal::InvalidAppId(id.to_string()));
            assert_eq!(refusal.error_text(), format!("Invalid appId: \"{id}\""));
        }
    }

    #[test]
    fn a_caller_protected_name_is_refused_trimmed_with_the_ts_text() {
        let refusal = per_game_name(
            "206060",
            &["GameLibSteamBridge-206060 ".to_string()],
            home(),
        )
        .unwrap_err();
        assert_eq!(
            refusal,
            GuardRefusal::Protected("GameLibSteamBridge-206060".to_string())
        );
        assert_eq!(
            refusal.error_text(),
            "Refusing to remove protected bottle \"GameLibSteamBridge-206060\"."
        );
    }

    #[test]
    fn a_blank_protected_name_protects_nothing_and_no_per_game_name_is_the_default() {
        assert!(per_game_name("206060", &["  ".to_string(), String::new()], home()).is_ok());
        assert!(per_game_name("206060", &[], home()).is_ok());
        // The shape of a per-game name excludes the shared bottle; the const assertion pins the name it excludes.
        assert_eq!(STEAM_BOTTLE_DEFAULT_NAME, "GameLibSteam");
        assert_ne!(
            bridge_bottle_name_for("206060").as_deref(),
            Some(STEAM_BOTTLE_DEFAULT_NAME)
        );
    }

    #[test]
    fn another_apps_protected_name_does_not_protect_this_one() {
        let protected = vec!["GameLibSteamBridge-20606".to_string()];
        assert!(per_game_name("206060", &protected, home()).is_ok());
        assert!(per_game_name("20606", &protected, home()).is_err());
    }

    #[test]
    fn adjacent_app_ids_name_different_bottles() {
        let short = per_game_name("20606", &[], home()).unwrap();
        let long = per_game_name("206060", &[], home()).unwrap();
        assert_ne!(short, long);
        assert_eq!(short, "GameLibSteamBridge-20606");
        assert_eq!(long, "GameLibSteamBridge-206060");
    }

    #[test]
    fn containment_holds_for_a_normal_home_and_names_only_one_segment() {
        assert!(is_direct_child(home(), "GameLibSteamBridge-1"));
        assert!(!is_direct_child(home(), "a/b"));
        assert!(!is_direct_child(home(), ".."));
        assert!(!is_direct_child(home(), "."));
        assert!(!is_direct_child(home(), ""));
        assert!(!is_direct_child(home(), "/abs"));
    }

    #[test]
    fn the_outside_text_is_the_ts_text() {
        assert_eq!(
            GuardRefusal::OutsideBottles("N".to_string()).error_text(),
            "Refusing to remove \"N\": outside the Bottles directory."
        );
        assert_eq!(
            GuardRefusal::UnsafeName("N".to_string()).error_text(),
            "Invalid bottle name: \"N\""
        );
    }

    #[test]
    fn a_per_game_name_gives_back_its_app_id() {
        assert_eq!(per_game_app_id("GameLibSteamBridge-206060"), Some("206060"));
        assert_eq!(per_game_app_id("GameLibSteamBridge-1"), Some("1"));
    }

    #[test]
    fn a_prefix_or_look_alike_gives_no_app_id() {
        for name in [
            "GameLibSteamBridge-206060x",
            "GameLibSteamBridge-",
            "GameLibSteamBridge-20 6",
            "GameLibSteamBridge--1",
            "GameLibSteamBridge",
            "a/../b",
            "GameLibSteam",
            "",
            "xGameLibSteamBridge-1",
        ] {
            assert_eq!(per_game_app_id(name), None, "{name:?}");
        }
    }

    /// 96.3-06 (Pitfall 7): the shared Steam bottle `GameLibSteam` hosts the Windows Steam client, so no per-game entry may
    /// ever resolve or name it. Padded spellings included.
    #[test]
    fn every_per_game_entry_refuses_the_shared_bottle_name_padded_or_not() {
        for shared in [
            STEAM_BOTTLE_DEFAULT_NAME,
            " GameLibSteam ",
            "GameLibSteam ",
            " GameLibSteam",
            "GameLibSteam\n",
        ] {
            // As an appId: no per-game name at all.
            for protected in [vec![], vec![shared.to_string()]] {
                assert_eq!(
                    per_game_name(shared, &protected, home()),
                    Err(GuardRefusal::InvalidAppId(shared.to_string())),
                    "appId {shared:?}"
                );
            }
            // As a bottle name: no appId belongs to it.
            assert_eq!(per_game_app_id(shared), None, "bottle {shared:?}");
        }
        // No numeric appId yields it either, and a caller's protected shared name changes nothing about a per-game one.
        for id in ["0", "1", "206060", "4294967295", "99999999999999999999"] {
            let name = per_game_name(id, &[" GameLibSteam ".to_string()], home())
                .expect("a per-game name");
            assert_ne!(name, STEAM_BOTTLE_DEFAULT_NAME);
            assert_eq!(per_game_app_id(&name), Some(id));
        }
        // The one definition is the engine's; its own removal cannot build this name either.
        assert_eq!(
            STEAM_BOTTLE_DEFAULT_NAME,
            gamelib_engine::bottles::paths::STEAM_BOTTLE_DEFAULT_NAME
        );
    }
}
