//! The overlay's input check (`checkOverlayInputs`, `overlayLaunch.ts`, ported in 97.2-02): Mac Steam's two injected
//! dylibs and GameLib's own overlay shim must be regular files before the overlay is armed.
//!
//! **The stat/lstat split (RESEARCH Pitfall 5, T-60-07-03).** The two Steam dylibs sit in the user's own Steam install,
//! which may legitimately be reached through links, so they are checked with [`std::fs::metadata`] (it follows a link). The
//! shim is GameLib's own file, so it is checked with [`std::fs::symlink_metadata`]: a link there is never legitimate and is
//! refused, not followed. Using one call for all three would either refuse a linked Steam install or accept a linked shim.
//!
//! The check only reads metadata and writes nothing. A cause is the TypeScript's own words (a file name or `overlay shim`,
//! never a path), so a notice built from it names no part of the user's home (T-28-04).

use std::fs;
use std::path::Path;

use super::notice::{overlay_step_error, OverlayStep, OverlayStepError};

/// The two Mac Steam dylibs the overlay injects, checked in this order (`checkOverlayInputs`).
pub const STEAM_OVERLAY_DYLIBS: [&str; 2] = ["steamloader.dylib", "gameoverlayrenderer.dylib"];

/// `checkOverlayInputs`: `Ok(())` when both Steam dylibs (followed through links) and the shim (not followed) are regular
/// files, else the first failing step: `steam-dylibs` (`<name> is not a file` for a directory or other kind, `<name>
/// missing` when it cannot be read at all) before `shim` (`overlay shim is not a file`, `overlay shim missing`).
pub fn check_overlay_inputs(
    shim_path: &Path,
    steam_bin_dir: &Path,
) -> Result<(), OverlayStepError> {
    for name in STEAM_OVERLAY_DYLIBS {
        match fs::metadata(steam_bin_dir.join(name)) {
            Ok(meta) if meta.is_file() => {}
            Ok(_) => {
                return Err(overlay_step_error(
                    OverlayStep::SteamDylibs,
                    &format!("{name} is not a file"),
                ))
            }
            Err(_) => {
                return Err(overlay_step_error(
                    OverlayStep::SteamDylibs,
                    &format!("{name} missing"),
                ))
            }
        }
    }
    match fs::symlink_metadata(shim_path) {
        Ok(meta) if meta.is_file() => Ok(()),
        Ok(_) => Err(overlay_step_error(
            OverlayStep::Shim,
            "overlay shim is not a file",
        )),
        Err(_) => Err(overlay_step_error(
            OverlayStep::Shim,
            "overlay shim missing",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn steam_dylibs_are_followed_through_links_and_the_shim_is_not() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().expect("a temp dir");
        let real = dir.path().join("real");
        fs::create_dir(&real).expect("make a folder");
        let steam = dir.path().join("steam");
        fs::create_dir(&steam).expect("make a folder");
        for name in STEAM_OVERLAY_DYLIBS {
            fs::write(real.join(name), "x").expect("seed a dylib");
            symlink(real.join(name), steam.join(name)).expect("link a dylib");
        }
        fs::write(real.join("shim.dylib"), "x").expect("seed a shim");
        let linked = dir.path().join("linked-shim.dylib");
        symlink(real.join("shim.dylib"), &linked).expect("link the shim");
        assert_eq!(
            check_overlay_inputs(&real.join("shim.dylib"), &steam),
            Ok(())
        );
        let refused = check_overlay_inputs(&linked, &steam).expect_err("a linked shim is refused");
        assert_eq!(refused.step, OverlayStep::Shim);
        assert_eq!(refused.cause, "overlay shim is not a file");
    }

    #[test]
    fn the_first_failing_input_is_the_one_named() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let err = check_overlay_inputs(&dir.path().join("none.dylib"), dir.path())
            .expect_err("nothing is there");
        assert_eq!(err.step, OverlayStep::SteamDylibs);
        assert_eq!(err.cause, "steamloader.dylib missing");
    }
}
