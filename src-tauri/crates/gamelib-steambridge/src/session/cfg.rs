//! The `gamelib_bridge.cfg` writer (96.2-02, STM-04): the Rust port of `bridgeConfig.ts`'s `writeBridgeConfig`
//! and `containedWrite.ts`'s `writeFileAtomicallyWithin`. The launch op (96.2-07) calls it with the secret it never
//! hands to TypeScript (T-96-34).
//!
//! What it writes (byte-equal to the TypeScript): `port=<p>`, `appid=<id>`, `secret=<hex>`, one
//! `iface.<family>=<version>` line per interface version in insertion order, then every well-formed `fix.` line,
//! newline-terminated. One copy goes beside the exe and one beside each distinct shim directory (the shim reads it
//! beside its own module), directories deduplicated in first-seen order. The shim paths, fix lines and interface
//! versions are the TypeScript head's data (D-06).
//!
//! The guards, in the TypeScript order, all before a byte reaches disk:
//! 1. the appId is numeric (it names the per-game bottle, `GameLibSteamBridge-<appId>`, and no other);
//! 2. the port is in 1024-65535 (the request takes a `u16`, so the upper bound is the type);
//! 3. the exe and every shim path resolve inside that bottle (a lexical check, component-wise, so the sibling
//!    bottle `GameLibSteamBridge-2060600` is outside `GameLibSteamBridge-206060`);
//! 4. every target folder, resolved through every link, sits strictly inside the bottle's own real path
//!    ([`parent_is_within_bottle`]): a directory link inside the bottle that points out of it is refused. The whole
//!    set is validated before the first copy is written, so one bad path writes nothing.
//!
//! Each copy goes through [`write_bytes_atomically_private`]: a same-directory exclusive temp (a stale entry at the
//! temp path, a link included, is removed and never followed), mode 0600 on the open descriptor, synced, renamed
//! over the target.
//!
//! **Deliberate differences from the TypeScript** (no other behaviour differs):
//! - Error texts are fixed words with no path (T-28-04). The TypeScript embedded the exe or shim path.
//! - The secret is a [`Secret`] the helper minted (T-96-34), not a string matched against a pattern: the writer's
//!   signature admits no other source, and no log line or error carries it or its length.
//! - An interface-version entry holding CR or LF is dropped with a warning, as a malformed fix line is: either
//!   would otherwise write an extra line into a file the shim parses line by line.

use std::fs;
use std::path::{Path, PathBuf};

use gamelib_steaminstall::bridge_facts::{bottle_dir, bridge_bottle_name_for};

use crate::helper::secret::Secret;
use crate::originals::{parent_is_within_bottle, write_bytes_atomically_private};
use crate::walk::{is_contained_within, lexical_resolve};

/// The file name every copy has, beside the exe and beside each shim.
pub const BRIDGE_CONFIG_FILENAME: &str = "gamelib_bridge.cfg";

/// The lowest port the helper may listen on (`MIN_EPHEMERAL_PORT`): never a privileged port.
const MIN_PORT: u16 = 1024;

/// The mode of every copy: the file carries the launch secret.
const CFG_MODE: u32 = 0o600;

/// What to write. Built by the launch op; derives no `Debug` (T-28-04): it holds paths and a secret.
pub struct CfgRequest<'a> {
    /// The user's home, from which the Bottles root is derived.
    pub user_home: &'a Path,
    /// The game's Steam app id. Numeric only; it names the per-game bottle.
    pub app_id: &'a str,
    /// The game exe. The first copy goes beside it.
    pub exe_path: &'a Path,
    /// The helper's port.
    pub port: u16,
    /// The helper's launch secret, as minted by the helper (T-96-34).
    pub secret: &'a Secret,
    /// Every placed shim; one copy goes beside each distinct folder.
    pub shim_paths: &'a [PathBuf],
    /// `(family, version)` pairs, written as `iface.<family>=<version>` in the order given.
    pub interface_versions: &'a [(String, String)],
    /// Known-fix lines (`fix.<feature>=<value>`); a line that does not start `fix.` or holds CR or LF is dropped.
    pub fix_lines: &'a [String],
}

/// What was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CfgWritten {
    /// The number of copies: the exe folder plus each distinct shim folder.
    pub copies: usize,
}

/// Why nothing (or not everything) was written. A fixed word each: never a path, never the secret (T-28-04).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CfgError {
    /// The appId is not numeric.
    InvalidAppId,
    /// The port is below 1024.
    InvalidPort,
    /// The exe is outside the app's own bottle (lexically, or through a link in its folder).
    ExeOutsideBottle,
    /// A shim path is outside the app's own bottle (lexically, or through a link in its folder).
    ShimOutsideBottle,
    /// A target folder is missing or a copy could not be written.
    WriteFailed,
}

impl CfgError {
    /// The fixed error word.
    pub fn as_str(self) -> &'static str {
        match self {
            CfgError::InvalidAppId => "cfg:invalid-app-id",
            CfgError::InvalidPort => "cfg:invalid-port",
            CfgError::ExeOutsideBottle => "cfg:exe-outside-bottle",
            CfgError::ShimOutsideBottle => "cfg:shim-outside-bottle",
            CfgError::WriteFailed => "cfg:write-failed",
        }
    }
}

/// Where a target folder came from, so a refusal names the right word.
#[derive(Clone, Copy)]
enum Origin {
    Exe,
    Shim,
}

impl Origin {
    fn outside(self) -> CfgError {
        match self {
            Origin::Exe => CfgError::ExeOutsideBottle,
            Origin::Shim => CfgError::ShimOutsideBottle,
        }
    }
}

/// True when `text` carries a line break: it would write an extra line into a file parsed line by line.
fn has_line_break(text: &str) -> bool {
    text.contains(['\r', '\n'])
}

/// The cfg text for `request`, malformed fix lines and interface versions dropped (one warning each naming the
/// app id only). The order is the TypeScript's.
fn build_content(request: &CfgRequest<'_>) -> String {
    let mut lines = vec![
        format!("port={}", request.port),
        format!("appid={}", request.app_id),
        format!("secret={}", request.secret.for_cfg()),
    ];
    for (family, version) in request.interface_versions {
        if has_line_break(family) || has_line_break(version) {
            log::warn!(
                "steambridge cfg: dropped a malformed interface version for appId {}",
                request.app_id
            );
            continue;
        }
        lines.push(format!("iface.{family}={version}"));
    }
    for line in request.fix_lines {
        if !line.starts_with("fix.") || has_line_break(line) {
            log::warn!(
                "steambridge cfg: dropped a malformed fix line for appId {}",
                request.app_id
            );
            continue;
        }
        lines.push(line.clone());
    }
    let mut content = lines.join("\n");
    content.push('\n');
    content
}

/// The target folders, exe folder first then each new shim folder, each with where it came from. Every path is
/// checked to sit inside `bottle` lexically; one escape refuses the whole call.
fn target_dirs(
    request: &CfgRequest<'_>,
    bottle: &Path,
) -> Result<Vec<(PathBuf, Origin)>, CfgError> {
    let exe = lexical_resolve(request.exe_path);
    if !is_contained_within(bottle, &exe) {
        return Err(CfgError::ExeOutsideBottle);
    }
    let Some(exe_dir) = exe.parent() else {
        return Err(CfgError::ExeOutsideBottle);
    };
    let mut dirs = vec![(exe_dir.to_path_buf(), Origin::Exe)];
    for shim in request.shim_paths {
        let shim = lexical_resolve(shim);
        if !is_contained_within(bottle, &shim) {
            return Err(CfgError::ShimOutsideBottle);
        }
        let Some(shim_dir) = shim.parent() else {
            return Err(CfgError::ShimOutsideBottle);
        };
        if !dirs.iter().any(|(dir, _)| dir == shim_dir) {
            dirs.push((shim_dir.to_path_buf(), Origin::Shim));
        }
    }
    Ok(dirs)
}

/// Checks that `dir` exists and, resolved through every link, holds `target` strictly inside `bottle`'s real path.
fn check_real_parent(
    bottle: &Path,
    dir: &Path,
    target: &Path,
    origin: Origin,
) -> Result<(), CfgError> {
    // A missing folder is a write failure (this writer never creates one), not an escape.
    if !fs::metadata(dir).is_ok_and(|meta| meta.is_dir()) {
        return Err(CfgError::WriteFailed);
    }
    if !parent_is_within_bottle(bottle, target) {
        return Err(origin.outside());
    }
    Ok(())
}

/// Writes `gamelib_bridge.cfg` beside the exe and beside each distinct shim folder. Refuses before touching disk
/// (see the module header); a write that fails part-way answers [`CfgError::WriteFailed`].
pub fn write_bridge_config(request: &CfgRequest<'_>) -> Result<CfgWritten, CfgError> {
    // The per-game bottle only, derived from the appId: no other bottle can be named through this writer.
    let Some(bottle_name) = bridge_bottle_name_for(request.app_id) else {
        return Err(CfgError::InvalidAppId);
    };
    if request.port < MIN_PORT {
        return Err(CfgError::InvalidPort);
    }
    let bottle = lexical_resolve(&bottle_dir(request.user_home, &bottle_name));

    let dirs = target_dirs(request, &bottle)?;
    let targets: Vec<(PathBuf, PathBuf, Origin)> = dirs
        .into_iter()
        .map(|(dir, origin)| {
            let target = dir.join(BRIDGE_CONFIG_FILENAME);
            (dir, target, origin)
        })
        .collect();
    // Every folder is resolved through its links before the first copy is written.
    for (dir, target, origin) in &targets {
        check_real_parent(&bottle, dir, target, *origin)?;
    }

    let content = build_content(request);
    for (dir, target, origin) in &targets {
        // Again at the write: the folder's links are re-resolved the moment before the temp is created.
        check_real_parent(&bottle, dir, target, *origin)?;
        if let Err(error) = write_bytes_atomically_private(target, content.as_bytes(), CFG_MODE) {
            log::warn!(
                "steambridge cfg: write failed for appId {} ({:?})",
                request.app_id,
                error.kind()
            );
            return Err(CfgError::WriteFailed);
        }
    }
    Ok(CfgWritten {
        copies: targets.len(),
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::helper::secret::new_secret;

    const APP: &str = "206060";
    const GOLDEN_DIR: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/golden/launch_flow/"
    );

    /// A temp HOME holding the bottle's game folder; returns the home and the exe path (the file is not created:
    /// the writer never reads it).
    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let home = tempfile::tempdir().unwrap();
        let bottle = bottle_dir(home.path(), "GameLibSteamBridge-206060");
        let game = bottle
            .join("drive_c")
            .join("Program Files (x86)")
            .join("Steam")
            .join("steamapps")
            .join("common")
            .join("Launch Fixture Game");
        fs::create_dir_all(&game).unwrap();
        let exe = game.join("LaunchFixture.exe");
        (home, exe)
    }

    fn request<'a>(
        home: &'a Path,
        exe: &'a Path,
        secret: &'a Secret,
        shims: &'a [PathBuf],
    ) -> CfgRequest<'a> {
        CfgRequest {
            user_home: home,
            app_id: APP,
            exe_path: exe,
            port: 40123,
            secret,
            shim_paths: shims,
            interface_versions: &[],
            fix_lines: &[],
        }
    }

    /// The `lines` of the first recorded cfg of `case`, joined as the file holds them, `<secret>` expanded.
    fn golden_cfg(case: &str, secret: &Secret) -> String {
        let text = fs::read_to_string(format!("{GOLDEN_DIR}{case}.json")).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let lines = value["steps"][0]["result"]["cfg"][0]["lines"]
            .as_array()
            .expect("a recorded cfg");
        let mut out = String::new();
        for line in lines {
            out.push_str(&line.as_str().unwrap().replace("<secret>", secret.for_cfg()));
            out.push('\n');
        }
        out
    }

    /// Every `gamelib_bridge.cfg` and temp file under `root`.
    fn find_cfg_and_temps(root: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with(BRIDGE_CONFIG_FILENAME) {
                    found.push(path);
                } else if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    stack.push(path);
                }
            }
        }
        found
    }

    #[test]
    fn the_plain_bridged_cfg_is_written_byte_equal_to_the_recording() {
        let (home, exe) = fixture();
        let secret = new_secret().unwrap();
        let written = write_bridge_config(&request(home.path(), &exe, &secret, &[])).unwrap();
        assert_eq!(written, CfgWritten { copies: 1 });
        let content =
            fs::read_to_string(exe.parent().unwrap().join(BRIDGE_CONFIG_FILENAME)).unwrap();
        assert_eq!(
            content,
            format!("port=40123\nappid=206060\nsecret={}\n", secret.for_cfg())
        );
        assert_eq!(
            content,
            golden_cfg("launch_flow--tcp-bridge-launch-succeeds", &secret)
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_copy_is_mode_0600_and_no_temp_is_left() {
        use std::os::unix::fs::PermissionsExt;
        let (home, exe) = fixture();
        let secret = new_secret().unwrap();
        write_bridge_config(&request(home.path(), &exe, &secret, &[])).unwrap();
        let target = exe.parent().unwrap().join(BRIDGE_CONFIG_FILENAME);
        let mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let left: Vec<_> = find_cfg_and_temps(home.path())
            .into_iter()
            .filter(|p| p != &target)
            .collect();
        assert!(left.is_empty(), "no temp file is left: {left:?}");
    }

    #[cfg(unix)]
    #[test]
    fn a_planted_symlink_at_the_temp_path_is_removed_not_followed() {
        let (home, exe) = fixture();
        let secret = new_secret().unwrap();
        let outside = home.path().join("outside.txt");
        fs::write(&outside, "keep").unwrap();
        let temp = exe
            .parent()
            .unwrap()
            .join(format!("{BRIDGE_CONFIG_FILENAME}.gamelib-tmp"));
        std::os::unix::fs::symlink(&outside, &temp).unwrap();
        write_bridge_config(&request(home.path(), &exe, &secret, &[])).unwrap();
        assert_eq!(fs::read_to_string(&outside).unwrap(), "keep");
        assert!(
            fs::symlink_metadata(&temp).is_err(),
            "the temp link is gone"
        );
        assert!(exe.parent().unwrap().join(BRIDGE_CONFIG_FILENAME).is_file());
    }

    #[test]
    fn every_error_word_is_fixed_and_names_no_path() {
        for error in [
            CfgError::InvalidAppId,
            CfgError::InvalidPort,
            CfgError::ExeOutsideBottle,
            CfgError::ShimOutsideBottle,
            CfgError::WriteFailed,
        ] {
            assert!(error.as_str().starts_with("cfg:"));
            assert!(!error.as_str().contains(['/', '\\', ' ']));
        }
    }

    /// The recorded `iface.` pairs of the placed-with-verdict golden, the shape the verdict stores them in.
    fn iface_pairs() -> Vec<(String, String)> {
        vec![
            ("SteamUser".to_string(), "SteamUser019".to_string()),
            ("SteamUtils".to_string(), "SteamUtils008".to_string()),
        ]
    }

    fn written_cfg(dir: &Path) -> String {
        fs::read_to_string(dir.join(BRIDGE_CONFIG_FILENAME)).unwrap()
    }

    #[test]
    fn the_known_fix_golden_fix_lines_produce_the_recorded_lines() {
        let (home, exe) = fixture();
        let secret = new_secret().unwrap();
        let fixes = vec!["fix.wgl.hideExtensions=WGL_ARB_create_context*".to_string()];
        let mut req = request(home.path(), &exe, &secret, &[]);
        req.fix_lines = &fixes;
        write_bridge_config(&req).unwrap();
        assert_eq!(
            written_cfg(exe.parent().unwrap()),
            golden_cfg(
                "launch_flow--known-fix-shim-feature-lines-ride-in-the-cfg",
                &secret
            )
        );
    }

    #[test]
    fn the_placed_with_verdict_golden_interface_versions_produce_the_recorded_lines() {
        let (home, exe) = fixture();
        let secret = new_secret().unwrap();
        let pairs = iface_pairs();
        let mut req = request(home.path(), &exe, &secret, &[]);
        req.interface_versions = &pairs;
        write_bridge_config(&req).unwrap();
        assert_eq!(
            written_cfg(exe.parent().unwrap()),
            golden_cfg(
                "launch_flow--placed-with-verdict-persists-it-and-writes-its-interface-versions",
                &secret
            )
        );
    }

    #[test]
    fn interface_versions_come_before_fix_lines_in_insertion_order() {
        let (home, exe) = fixture();
        let secret = new_secret().unwrap();
        let pairs = vec![
            ("Z".to_string(), "Z1".to_string()),
            ("A".to_string(), "A1".to_string()),
        ];
        let fixes = vec!["fix.b=1".to_string(), "fix.a=2".to_string()];
        let mut req = request(home.path(), &exe, &secret, &[]);
        req.interface_versions = &pairs;
        req.fix_lines = &fixes;
        write_bridge_config(&req).unwrap();
        let lines: Vec<String> = written_cfg(exe.parent().unwrap())
            .lines()
            .skip(3)
            .map(str::to_string)
            .collect();
        assert_eq!(lines, ["iface.Z=Z1", "iface.A=A1", "fix.b=1", "fix.a=2"]);
    }

    #[test]
    fn a_malformed_fix_line_or_interface_version_is_dropped_and_the_rest_are_written() {
        let (home, exe) = fixture();
        let secret = new_secret().unwrap();
        let fixes = vec![
            "not-a-fix=1".to_string(),
            "fix.a=1\nsecret=evil".to_string(),
            "fix.b=1\r".to_string(),
            "fix.ok=1".to_string(),
        ];
        let pairs = vec![
            ("Bad\nFamily".to_string(), "V1".to_string()),
            ("SteamUser".to_string(), "V\r1".to_string()),
            ("SteamUtils".to_string(), "SteamUtils008".to_string()),
        ];
        let mut req = request(home.path(), &exe, &secret, &[]);
        req.fix_lines = &fixes;
        req.interface_versions = &pairs;
        write_bridge_config(&req).unwrap();
        let content = written_cfg(exe.parent().unwrap());
        assert_eq!(
            content,
            format!(
                "port=40123\nappid=206060\nsecret={}\niface.SteamUtils=SteamUtils008\nfix.ok=1\n",
                secret.for_cfg()
            )
        );
        assert_eq!(content.matches("secret=").count(), 1);
    }

    #[test]
    fn no_interface_versions_and_no_fix_lines_write_the_three_base_lines_and_one_copy() {
        let (home, exe) = fixture();
        let secret = new_secret().unwrap();
        let written = write_bridge_config(&request(home.path(), &exe, &secret, &[])).unwrap();
        assert_eq!(written.copies, 1);
        assert_eq!(written_cfg(exe.parent().unwrap()).lines().count(), 3);
        assert_eq!(find_cfg_and_temps(home.path()).len(), 1);
    }

    #[test]
    fn a_non_numeric_app_id_or_a_low_port_refuses_before_any_file_exists() {
        let (home, exe) = fixture();
        let secret = new_secret().unwrap();
        let mut req = request(home.path(), &exe, &secret, &[]);
        for bad in ["abc", "", "206060x", "20 6", "../206060", "-1"] {
            req.app_id = bad;
            assert_eq!(
                write_bridge_config(&req).unwrap_err(),
                CfgError::InvalidAppId
            );
        }
        req.app_id = APP;
        for bad in [0u16, 1, 1023] {
            req.port = bad;
            assert_eq!(
                write_bridge_config(&req).unwrap_err(),
                CfgError::InvalidPort
            );
        }
        assert!(
            find_cfg_and_temps(home.path()).is_empty(),
            "no refusal left a file"
        );
        req.port = 1024;
        assert!(write_bridge_config(&req).is_ok(), "1024 is the lowest port");
        req.port = 65535;
        assert!(
            write_bridge_config(&req).is_ok(),
            "65535 is the highest port"
        );
    }

    #[test]
    fn an_exe_outside_the_bottle_or_in_a_sibling_bottle_refuses_and_writes_nothing() {
        let (home, _exe) = fixture();
        let secret = new_secret().unwrap();
        let outside_dir = home.path().join("Library/Application Support/Outside");
        let sibling_dir = bottle_dir(home.path(), "GameLibSteamBridge-2060600").join("drive_c");
        let traversal = bottle_dir(home.path(), "GameLibSteamBridge-206060")
            .join("..")
            .join("GameLibSteamBridge-2060600")
            .join("drive_c")
            .join("Elsewhere.exe");
        for dir in [&outside_dir, &sibling_dir] {
            fs::create_dir_all(dir).unwrap();
        }
        for bad in [
            outside_dir.join("Elsewhere.exe"),
            sibling_dir.join("Elsewhere.exe"),
            traversal,
            PathBuf::from("Elsewhere.exe"),
        ] {
            let req = request(home.path(), &bad, &secret, &[]);
            assert_eq!(
                write_bridge_config(&req).unwrap_err(),
                CfgError::ExeOutsideBottle
            );
        }
        assert!(
            find_cfg_and_temps(home.path()).is_empty(),
            "no file was created anywhere"
        );
    }

    #[test]
    fn one_shim_path_outside_the_bottle_refuses_the_whole_call_and_writes_nothing() {
        let (home, exe) = fixture();
        let secret = new_secret().unwrap();
        let outside_dir = home.path().join("Library/Application Support/Outside");
        fs::create_dir_all(&outside_dir).unwrap();
        fs::create_dir_all(exe.parent().unwrap().join("x64")).unwrap();
        let shims = vec![
            exe.parent().unwrap().join("x64").join("steam_api64.dll"),
            outside_dir.join("Elsewhere.exe"),
        ];
        let err = write_bridge_config(&request(home.path(), &exe, &secret, &shims)).unwrap_err();
        assert_eq!(err, CfgError::ShimOutsideBottle);
        assert!(
            find_cfg_and_temps(home.path()).is_empty(),
            "the exe folder and the valid shim folder got no copy either"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_shim_folder_that_leads_out_of_the_bottle_writes_no_copy() {
        let (home, exe) = fixture();
        let secret = new_secret().unwrap();
        let outside = home.path().join("elsewhere");
        fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, exe.parent().unwrap().join("x64")).unwrap();
        let shims = vec![exe.parent().unwrap().join("x64").join("steam_api64.dll")];
        let err = write_bridge_config(&request(home.path(), &exe, &secret, &shims)).unwrap_err();
        assert_eq!(err, CfgError::ShimOutsideBottle);
        assert!(
            find_cfg_and_temps(home.path()).is_empty(),
            "neither the exe folder nor the link target holds a copy"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_exe_folder_that_leads_out_of_the_bottle_writes_no_copy() {
        let (home, _exe) = fixture();
        let secret = new_secret().unwrap();
        let bottle = bottle_dir(home.path(), "GameLibSteamBridge-206060");
        let outside = home.path().join("elsewhere");
        fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, bottle.join("linked")).unwrap();
        let exe = bottle.join("linked").join("Game.exe");
        let err = write_bridge_config(&request(home.path(), &exe, &secret, &[])).unwrap_err();
        assert_eq!(err, CfgError::ExeOutsideBottle);
        assert!(find_cfg_and_temps(home.path()).is_empty());
    }

    #[test]
    fn a_missing_target_folder_is_a_write_failure_and_nothing_is_created() {
        let (home, exe) = fixture();
        let secret = new_secret().unwrap();
        let shims = vec![exe.parent().unwrap().join("absent").join("steam_api64.dll")];
        let err = write_bridge_config(&request(home.path(), &exe, &secret, &shims)).unwrap_err();
        assert_eq!(err, CfgError::WriteFailed);
        assert!(find_cfg_and_temps(home.path()).is_empty());
        assert!(!exe.parent().unwrap().join("absent").exists());
    }

    #[test]
    fn a_shim_in_a_second_folder_writes_two_copies() {
        let (home, exe) = fixture();
        let secret = new_secret().unwrap();
        let game = exe.parent().unwrap();
        fs::create_dir_all(game.join("x64")).unwrap();
        let shims = vec![
            game.join("steam_api.dll"),
            game.join("x64").join("steam_api64.dll"),
        ];
        let written = write_bridge_config(&request(home.path(), &exe, &secret, &shims)).unwrap();
        assert_eq!(written.copies, 2);
        assert_eq!(written_cfg(game), written_cfg(&game.join("x64")));
        assert_eq!(find_cfg_and_temps(home.path()).len(), 2);
    }

    #[test]
    fn shims_sharing_one_folder_or_the_exe_folder_write_one_copy_per_folder() {
        let (home, exe) = fixture();
        let secret = new_secret().unwrap();
        let game = exe.parent().unwrap();
        fs::create_dir_all(game.join("Plugins")).unwrap();
        let shims = vec![
            game.join("steam_api.dll"),
            game.join("Plugins").join("a.dll"),
            game.join("Plugins").join("b.dll"),
            game.join("..").join("Launch Fixture Game").join("c.dll"),
        ];
        let written = write_bridge_config(&request(home.path(), &exe, &secret, &shims)).unwrap();
        assert_eq!(written.copies, 2);
        assert_eq!(find_cfg_and_temps(home.path()).len(), 2);
    }
}
