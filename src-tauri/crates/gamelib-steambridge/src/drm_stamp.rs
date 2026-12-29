//! The DRM stamp on a placement result (95-10), ported from `shimDrmWrapper.ts`, `drm/drmScanExe.ts`
//! (`detectLaunchDrmWrapper`, `containedGameExeReal`) and the stamping half of `placeShimForGame`
//! (`shimGenerate.ts`).
//!
//! The stamp only reports. The shim is placed either way and no byte of any exe is edited, decrypted or
//! answered for (the DRM boundary, T-95-29): every read here is a ranged scan through the
//! [`PeScans`](crate::ports::PeScans) port, in `gamelib-scan`, and the launch exe is opened only through a
//! real path that `scan_contained_real` confirmed lies inside the real path of the game folder.
//!
//! The stamp runs after a non-error result (the exe-containment check has passed), and reads CEG from the
//! same exe the resolver chose for `drmWrapper` (CR-02): for an Unreal title that is the Shipping exe that
//! carries `.bind`, not the bootstrap stub.
//!
//! The TypeScript's no-bottle fallback (`containedGameExeReal` when no bottle name sanitised) is not ported:
//! it ran only for a bottle name the placement had already refused, so no result reached it.
//!
//! Secret hygiene (T-28-04): nothing here logs a path.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::ports::{BridgeCtx, PeScans};
use crate::verdict::ScanArch;
use crate::walk::{find_unreal_layout, lexical_resolve, read_file_effective_arch};

/// `'steamstub' | 'none'`: what the section scan said about an exe it could read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrapper {
    Steamstub,
    None,
}

impl Wrapper {
    /// The recorded word.
    pub fn as_str(self) -> &'static str {
        match self {
            Wrapper::Steamstub => "steamstub",
            Wrapper::None => "none",
        }
    }
}

/// `SteamExeDrmSignal | null | undefined` of the TypeScript: [`DrmSignal::Absent`] is `undefined` (not
/// checked, or the exe did not read or parse), [`DrmSignal::Clean`] is `null`, [`DrmSignal::Ceg`] the markers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DrmSignal {
    Absent,
    Clean,
    Ceg(Vec<String>),
}

/// `LaunchDrmWrapper`: the wrapper the launch resolver found and the exe that carries it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchDrmWrapper {
    /// `None` is `undefined`: nothing was read.
    pub drm_wrapper: Option<Wrapper>,
    pub drm_exe: PathBuf,
}

/// Why a containment check answered no real path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NotContained {
    /// `root-unresolvable`: the game folder itself could not be resolved.
    RootUnresolvable,
    /// Any other refusal, or a transport failure.
    Other,
}

/// `containedUnder`: the real path of `path` when it resolves inside `root_dir`. A transport failure is
/// treated as not contained.
fn contained_under(
    scans: &dyn PeScans,
    root_dir: &Path,
    path: &Path,
) -> Result<PathBuf, NotContained> {
    let Ok(reply) = scans.contained_real(path, root_dir) else {
        log::warn!("steambridge: a containment check failed; treating the exe as not contained");
        return Err(NotContained::Other);
    };
    if let Some(real) = reply["real"].as_str() {
        return Ok(PathBuf::from(real));
    }
    match reply["reason"].as_str() {
        Some("root-unresolvable") => Err(NotContained::RootUnresolvable),
        _ => Err(NotContained::Other),
    }
}

/// `containedGameExeReal`: the real path of `exe` when it resolves inside `realpath(dirname(exe))`, else
/// `None`. Only this path is ever opened.
pub fn contained_game_exe_real(ctx: &BridgeCtx, exe: &Path) -> Option<PathBuf> {
    contained_under(ctx.scans.as_ref(), exe.parent()?, exe).ok()
}

/// `detectDrmWrapper`: true SteamStub detection from the section table. `None` when the exe could not be
/// read (a failed scan or a read error), never a failure.
pub fn detect_drm_wrapper(ctx: &BridgeCtx, exe: &Path) -> Option<Wrapper> {
    detect_drm_wrapper_with(ctx.scans.as_ref(), exe)
}

/// [`detect_drm_wrapper`] over the scans alone, for a caller with no bridge (quick 261229-vij).
pub fn detect_drm_wrapper_with(scans: &dyn PeScans, exe: &Path) -> Option<Wrapper> {
    let Ok(reply) = scans.steamstub_section(exe) else {
        log::warn!("steambridge: the SteamStub section scan failed");
        return None;
    };
    match reply["drmWrapper"].as_str() {
        Some("steamstub") => Some(Wrapper::Steamstub),
        Some("none") => Some(Wrapper::None),
        _ => {
            log::warn!("steambridge: the SteamStub section scan could not read the exe");
            None
        }
    }
}

/// `detectLaunchDrmWrapper` (Gap 11, 56-19): UE-aware SteamStub detection. The launch exe first; when it
/// does not carry `.bind`, an Unreal title's Shipping exes in path order (each contained under the game
/// folder). Never fails: every refusal falls back to the launch exe's own answer.
pub fn detect_launch_drm_wrapper(
    ctx: &BridgeCtx,
    bottle_dir: &Path,
    exe: &Path,
) -> LaunchDrmWrapper {
    detect_launch_drm_wrapper_with(ctx.scans.as_ref(), bottle_dir, exe)
}

/// [`detect_launch_drm_wrapper`] over the scans alone. `container` is the folder the game's layout must stay
/// inside: a bridge bottle, or the install folder of a game with no bottle (quick 261229-vij).
pub fn detect_launch_drm_wrapper_with(
    scans: &dyn PeScans,
    container: &Path,
    exe: &Path,
) -> LaunchDrmWrapper {
    let game_dir = exe.parent().unwrap_or_else(|| Path::new(""));
    let launch_result = match contained_under(scans, game_dir, exe) {
        Err(NotContained::RootUnresolvable) => {
            return LaunchDrmWrapper {
                drm_wrapper: None,
                drm_exe: exe.to_path_buf(),
            };
        }
        Err(NotContained::Other) => None,
        Ok(real) => detect_drm_wrapper_with(scans, &real),
    };
    let own = LaunchDrmWrapper {
        drm_wrapper: launch_result,
        drm_exe: exe.to_path_buf(),
    };
    if launch_result == Some(Wrapper::Steamstub) {
        return own;
    }
    let Some(layout) = find_unreal_layout(container, game_dir) else {
        return own;
    };
    let mut candidates = layout.shipping_exes;
    candidates.sort_by_key(|p| p.to_string_lossy().into_owned());
    for candidate in candidates {
        if !candidate.to_string_lossy().to_lowercase().ends_with(".exe") {
            continue;
        }
        let Ok(real) = contained_under(scans, game_dir, &candidate) else {
            continue;
        };
        if detect_drm_wrapper_with(scans, &real) == Some(Wrapper::Steamstub) {
            return LaunchDrmWrapper {
                drm_wrapper: Some(Wrapper::Steamstub),
                drm_exe: lexical_resolve(&candidate),
            };
        }
    }
    own
}

/// `detectExeSteamDrm`: the CEG markers of an exe, by a ranged PE resource scan. [`DrmSignal::Absent`] when
/// the PE did not read or parse (treated as not CEG), [`DrmSignal::Clean`] when it parsed and has no marker.
pub fn detect_exe_steam_drm(ctx: &BridgeCtx, exe: &Path) -> DrmSignal {
    detect_exe_steam_drm_with(ctx.scans.as_ref(), exe)
}

/// [`detect_exe_steam_drm`] over the scans alone (quick 261229-vij).
pub fn detect_exe_steam_drm_with(scans: &dyn PeScans, exe: &Path) -> DrmSignal {
    let Ok(reply) = scans.steam_drm(exe) else {
        log::warn!("steambridge: the Steam DRM scan failed; treating the exe as not CEG");
        return DrmSignal::Absent;
    };
    if !reply["readError"].is_null() {
        log::warn!(
            "steambridge: the Steam DRM scan could not read the exe; treating it as not CEG"
        );
        return DrmSignal::Absent;
    }
    if reply["parsed"].as_bool() != Some(true) {
        log::warn!("steambridge: the exe did not parse as a PE; treating it as not CEG");
        return DrmSignal::Absent;
    }
    let markers: Vec<String> = reply["cegMarkers"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    if markers.is_empty() {
        DrmSignal::Clean
    } else {
        log::warn!("steambridge: Steam CEG DRM detected in the exe");
        DrmSignal::Ceg(markers)
    }
}

/// What the stamp adds to a result that carries a shim outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// `exeArch`: the arch wine actually runs; `None` is the recorded `null` (not a PE).
    pub exe_arch: Option<ScanArch>,
    /// `drmWrapper` of the result; absent when nothing was detected.
    pub drm_wrapper: Option<Wrapper>,
    /// `drm`.
    pub drm: DrmSignal,
}

/// The stamp of a placement of `exe`: `exeArch` from the effective arch of the exe wine runs (the
/// bootstrap, IN-06), `drmWrapper` and `drm` from the exe the launch resolver chose (CR-02).
pub fn stamp_for(ctx: &BridgeCtx, bottle_dir: &Path, exe: &Path) -> Stamp {
    let launch = detect_launch_drm_wrapper(ctx, bottle_dir, exe);
    let drm = detect_exe_steam_drm(ctx, &launch.drm_exe);
    if launch.drm_wrapper == Some(Wrapper::Steamstub) {
        log::info!("steambridge: the launch exe carries a SteamStub .bind section");
    }
    Stamp {
        exe_arch: read_file_effective_arch(exe),
        drm_wrapper: launch.drm_wrapper,
        drm,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::test_support::NoCm;
    use crate::ports::{BridgePaths, BridgeStore, PeScans};
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    struct NoStore;

    impl BridgeStore for NoStore {
        fn bridge_record(&self, _: &str) -> Option<Value> {
            None
        }
        fn replace_bridge_record(&self, _: &str, _: Option<Value>) -> Result<bool, String> {
            Err("read-only".to_string())
        }
    }

    /// A scan port answering from fixed replies, counting the calls it saw.
    struct Fixed {
        contained: Result<Value, String>,
        steamstub: Result<Value, String>,
        drm: Result<Value, String>,
        calls: Mutex<Vec<&'static str>>,
    }

    impl PeScans for Fixed {
        fn steam_api_imports(&self, _: &Path, _: &str) -> Result<Value, String> {
            Err("unscripted".to_string())
        }
        fn pe_imported_dlls(&self, _: &Path) -> Result<Value, String> {
            Err("unscripted".to_string())
        }
        fn contained_real(&self, path: &Path, _: &Path) -> Result<Value, String> {
            self.calls.lock().unwrap().push("contained");
            self.contained.clone().map(|v| {
                if v.is_null() {
                    json!({ "real": path, "reason": null })
                } else {
                    v
                }
            })
        }
        fn steam_drm(&self, _: &Path) -> Result<Value, String> {
            self.calls.lock().unwrap().push("drm");
            self.drm.clone()
        }
        fn steamstub_section(&self, _: &Path) -> Result<Value, String> {
            self.calls.lock().unwrap().push("steamstub");
            self.steamstub.clone()
        }
    }

    fn ctx_over(scans: Arc<Fixed>) -> BridgeCtx {
        BridgeCtx {
            store: Arc::new(NoStore),
            paths: BridgePaths {
                user_home: PathBuf::from("/h"),
                built_shim86: PathBuf::from("/h/a.dll"),
                built_shim64: PathBuf::from("/h/b.dll"),
            },
            scans,
            cm: Arc::new(NoCm),
            shutdown: gamelib_core::shutdown::Shutdown::new(),
        }
    }

    fn fixed(
        contained: Result<Value, String>,
        steamstub: Result<Value, String>,
        drm: Result<Value, String>,
    ) -> Arc<Fixed> {
        Arc::new(Fixed {
            contained,
            steamstub,
            drm,
            calls: Mutex::new(Vec::new()),
        })
    }

    #[test]
    fn a_steamstub_launch_exe_is_stamped_without_reading_anything_else() {
        let scans = fixed(
            Ok(Value::Null),
            Ok(json!({ "drmWrapper": "steamstub", "readError": null })),
            Ok(
                json!({ "parsed": true, "cegMarkers": [], "hasBindSection": true, "readError": null }),
            ),
        );
        let ctx = ctx_over(scans.clone());
        let got = detect_launch_drm_wrapper(&ctx, Path::new("/b"), Path::new("/b/g/Game.exe"));
        assert_eq!(got.drm_wrapper, Some(Wrapper::Steamstub));
        assert_eq!(got.drm_exe, PathBuf::from("/b/g/Game.exe"));
        assert_eq!(*scans.calls.lock().unwrap(), vec!["contained", "steamstub"]);
    }

    #[test]
    fn an_unresolvable_game_folder_reads_no_wrapper() {
        let scans = fixed(
            Ok(json!({ "real": null, "reason": "root-unresolvable" })),
            Ok(json!({ "drmWrapper": "steamstub", "readError": null })),
            Err("unscripted".to_string()),
        );
        let ctx = ctx_over(scans.clone());
        let got = detect_launch_drm_wrapper(&ctx, Path::new("/b"), Path::new("/b/g/Game.exe"));
        assert_eq!(got.drm_wrapper, None);
        assert_eq!(*scans.calls.lock().unwrap(), vec!["contained"]);
    }

    #[test]
    fn an_escaping_exe_is_never_opened_and_a_failed_check_is_not_contained() {
        for reply in [
            Ok(json!({ "real": null, "reason": "escapes" })),
            Err("transport down".to_string()),
        ] {
            let scans = fixed(
                reply,
                Ok(json!({ "drmWrapper": "steamstub" })),
                Err(String::new()),
            );
            let ctx = ctx_over(scans.clone());
            let got = detect_launch_drm_wrapper(&ctx, Path::new("/b"), Path::new("/b/g/Game.exe"));
            assert_eq!(got.drm_wrapper, None);
            assert_eq!(*scans.calls.lock().unwrap(), vec!["contained"]);
        }
    }

    #[test]
    fn a_wrapper_scan_that_cannot_read_is_no_answer() {
        let ctx = ctx_over(fixed(
            Ok(Value::Null),
            Ok(json!({ "drmWrapper": null, "readError": "short read" })),
            Err(String::new()),
        ));
        assert_eq!(detect_drm_wrapper(&ctx, Path::new("/b/Game.exe")), None);
        let down = ctx_over(fixed(
            Ok(Value::Null),
            Err("down".to_string()),
            Err(String::new()),
        ));
        assert_eq!(detect_drm_wrapper(&down, Path::new("/b/Game.exe")), None);
    }

    #[test]
    fn the_ceg_signal_follows_the_scan() {
        let with = |reply: Result<Value, String>| {
            let ctx = ctx_over(fixed(Ok(Value::Null), Err(String::new()), reply));
            detect_exe_steam_drm(&ctx, Path::new("/b/Game.exe"))
        };
        assert_eq!(
            with(Ok(
                json!({ "parsed": true, "cegMarkers": ["X"], "readError": null })
            )),
            DrmSignal::Ceg(vec!["X".to_string()])
        );
        assert_eq!(
            with(Ok(
                json!({ "parsed": true, "cegMarkers": [], "readError": null })
            )),
            DrmSignal::Clean
        );
        assert_eq!(
            with(Ok(
                json!({ "parsed": false, "cegMarkers": [], "readError": null })
            )),
            DrmSignal::Absent
        );
        assert_eq!(
            with(Ok(
                json!({ "parsed": false, "cegMarkers": [], "readError": "short read" })
            )),
            DrmSignal::Absent
        );
        assert_eq!(with(Err("down".to_string())), DrmSignal::Absent);
    }

    /// A scan port that records the exes whose SteamStub section it was asked for, and answers `steamstub`
    /// only for the exes whose name is in `bound`.
    struct ByName {
        bound: Vec<&'static str>,
        asked: Mutex<Vec<String>>,
    }

    impl PeScans for ByName {
        fn steam_api_imports(&self, _: &Path, _: &str) -> Result<Value, String> {
            Err("unscripted".to_string())
        }
        fn pe_imported_dlls(&self, _: &Path) -> Result<Value, String> {
            Err("unscripted".to_string())
        }
        fn contained_real(&self, path: &Path, _: &Path) -> Result<Value, String> {
            Ok(json!({ "real": path, "reason": null }))
        }
        fn steam_drm(&self, _: &Path) -> Result<Value, String> {
            Err("unscripted".to_string())
        }
        fn steamstub_section(&self, exe: &Path) -> Result<Value, String> {
            let name = exe.file_name().unwrap().to_string_lossy().into_owned();
            self.asked.lock().unwrap().push(name.clone());
            let wrapper = if self.bound.contains(&name.as_str()) {
                "steamstub"
            } else {
                "none"
            };
            Ok(json!({ "drmWrapper": wrapper, "readError": null }))
        }
    }

    /// An Unreal title: a stub exe beside `Engine/`, and one Shipping exe per project folder.
    fn unreal_tree(projects: &[&str]) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let bottle = std::fs::canonicalize(dir.path()).unwrap();
        let game = bottle.join("drive_c").join("Game");
        std::fs::create_dir_all(game.join("Engine")).unwrap();
        std::fs::write(game.join("Game.exe"), b"MZ").unwrap();
        for project in projects {
            let win64 = game.join(project).join("Binaries").join("Win64");
            std::fs::create_dir_all(&win64).unwrap();
            std::fs::write(win64.join(format!("{project}-Win64-Shipping.exe")), b"MZ").unwrap();
        }
        let exe = game.join("Game.exe");
        (dir, bottle, exe)
    }

    fn ctx_by_name(scans: Arc<ByName>) -> BridgeCtx {
        BridgeCtx {
            store: Arc::new(NoStore),
            paths: BridgePaths {
                user_home: PathBuf::from("/h"),
                built_shim86: PathBuf::from("/h/a.dll"),
                built_shim64: PathBuf::from("/h/b.dll"),
            },
            scans,
            cm: Arc::new(NoCm),
            shutdown: gamelib_core::shutdown::Shutdown::new(),
        }
    }

    #[test]
    fn an_unreal_shipping_exe_carrying_bind_is_the_wrapper_exe_and_candidates_go_in_path_order() {
        let (_dir, bottle, exe) = unreal_tree(&["Zed", "Alpha", "Mid"]);
        let scans = Arc::new(ByName {
            bound: vec!["Mid-Win64-Shipping.exe"],
            asked: Mutex::new(Vec::new()),
        });
        let got = detect_launch_drm_wrapper(&ctx_by_name(scans.clone()), &bottle, &exe);
        assert_eq!(got.drm_wrapper, Some(Wrapper::Steamstub));
        assert_eq!(
            got.drm_exe,
            exe.parent()
                .unwrap()
                .join("Mid")
                .join("Binaries")
                .join("Win64")
                .join("Mid-Win64-Shipping.exe")
        );
        // The launch exe first, then the Shipping exes in path order, stopping at the first `.bind`: Zed is
        // never read.
        assert_eq!(
            *scans.asked.lock().unwrap(),
            vec![
                "Game.exe",
                "Alpha-Win64-Shipping.exe",
                "Mid-Win64-Shipping.exe"
            ]
        );
    }

    #[test]
    fn an_unreal_title_with_no_bind_anywhere_keeps_the_launch_exe_and_reads_every_candidate() {
        let (_dir, bottle, exe) = unreal_tree(&["Alpha", "Zed"]);
        let scans = Arc::new(ByName {
            bound: Vec::new(),
            asked: Mutex::new(Vec::new()),
        });
        let got = detect_launch_drm_wrapper(&ctx_by_name(scans.clone()), &bottle, &exe);
        assert_eq!(got.drm_wrapper, Some(Wrapper::None));
        assert_eq!(got.drm_exe, exe);
        assert_eq!(scans.asked.lock().unwrap().len(), 3);
    }

    #[test]
    fn a_launch_exe_with_bind_is_the_wrapper_exe_and_no_candidate_is_read() {
        let (_dir, bottle, exe) = unreal_tree(&["Alpha"]);
        let scans = Arc::new(ByName {
            bound: vec!["Game.exe"],
            asked: Mutex::new(Vec::new()),
        });
        let got = detect_launch_drm_wrapper(&ctx_by_name(scans.clone()), &bottle, &exe);
        assert_eq!(got.drm_exe, exe);
        assert_eq!(*scans.asked.lock().unwrap(), vec!["Game.exe"]);
    }

    #[test]
    fn the_contained_real_path_of_a_game_exe_is_the_only_one_opened() {
        let scans = fixed(
            Ok(json!({ "real": "/real/g/Game.exe", "reason": null })),
            Err(String::new()),
            Err(String::new()),
        );
        let ctx = ctx_over(scans);
        assert_eq!(
            contained_game_exe_real(&ctx, Path::new("/links/g/Game.exe")),
            Some(PathBuf::from("/real/g/Game.exe"))
        );
        let refused = ctx_over(fixed(
            Ok(json!({ "real": null, "reason": "escapes" })),
            Err(String::new()),
            Err(String::new()),
        ));
        assert_eq!(
            contained_game_exe_real(&refused, Path::new("/links/g/Game.exe")),
            None
        );
    }

    #[test]
    fn the_words_of_a_wrapper_are_the_recorded_ones() {
        assert_eq!(Wrapper::Steamstub.as_str(), "steamstub");
        assert_eq!(Wrapper::None.as_str(), "none");
    }
}
