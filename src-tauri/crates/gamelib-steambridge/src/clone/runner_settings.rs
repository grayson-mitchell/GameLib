//! The DRM runner's bottle settings (`bridgeBottle.ts` `isValidDrmRunner`, `drmRunnerWineInstallation` and
//! `getDrmBridgeBottleSettings`, Phase 97.1-04).
//!
//! A SteamStub title keeps its own `GameLibSteamBridge-<appid>` bottle and only the runner changes, to GameLib's clone of
//! CrossOver (D-11): the settings of a runner are the stock bridge-bottle settings with `wineVersion` swapped to the
//! clone's `bin/wine` wrapper and `bin/wineserver`, kept `type: crossover` (the `bin/wine+CX_BOTTLE` launch form, the only
//! one 97.1 ports: it is the live form, `DRM_LAUNCH_FORM`). Every wine spawn for the title uses the same runner, or the
//! bottle's wineserver would be started by one runner and joined by another.
//!
//! A runner is accepted only when it is exactly the layout [`ready_for`](super::verify::ready_for) builds, for the kind
//! that asks (an overlay runner is not a DRM runner and the reverse): eight non-empty fields with no control character, an
//! absolute `cxRoot` of the shape `.../steam-bridge/<kind>/runners/crossover-<build>/CrossOver` whose build is the
//! runner's own, and every other path derived from it. Anything else is refused and no settings are built.
//!
//! Built dark (D-13): nothing registers a runner before the 97.3 cutover.

use serde_json::{json, Value};

use super::fs::dirname;
use super::verify::RunnerReady;
use crate::drm::mode::{is_control, is_crossover_build};
use crate::drm::paths::join_normalised;
use crate::head::ports::SettingsSource;
use crate::head::settings::{stock_bridge_bottle_settings, RunnerEntry, RunnerKind};
use gamelib_wine::wine_cmd::env::GameSettingsView;

/// The word for a runner that is not a valid runner of its kind (`getDrmBridgeBottleSettings: invalid DRM runner`).
pub const BAD_RUNNER: &str = "steambridge:clone-bad-runner";

/// The word for settings that could not be read as game settings once the runner was in them.
pub const SETTINGS_UNREADABLE: &str = "steambridge:clone-settings-unreadable";

/// The paths a launch needs from a runner (`DrmBridgeRunner`): `RunnerReady` is a structural superset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrmBridgeRunner {
    pub crossover_build: String,
    pub runner_dir: String,
    pub cx_root: String,
    pub wrapper_bin: String,
    pub wineloader_bin: String,
    pub wineserver_bin: String,
    pub windows_dll_dir: String,
    pub unix_dll_dir: String,
}

impl From<&RunnerReady> for DrmBridgeRunner {
    fn from(ready: &RunnerReady) -> DrmBridgeRunner {
        DrmBridgeRunner {
            crossover_build: ready.crossover_build.clone(),
            runner_dir: ready.runner_dir.clone(),
            cx_root: ready.cx_root.clone(),
            wrapper_bin: ready.wrapper_bin.clone(),
            wineloader_bin: ready.wineloader_bin.clone(),
            wineserver_bin: ready.wineserver_bin.clone(),
            windows_dll_dir: ready.windows_dll_dir.clone(),
            unix_dll_dir: ready.unix_dll_dir.clone(),
        }
    }
}

/// The wine installation a runner earns: its `bin/wine` wrapper as a `crossover` wine (`WineInstallation`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerWine {
    pub bin: String,
    pub wineserver: String,
    pub name: String,
}

impl RunnerWine {
    /// The installation as the settings hold it: `{ bin, wineserver, type: 'crossover', name }`.
    pub fn to_value(&self) -> Value {
        json!({
            "bin": self.bin,
            "wineserver": self.wineserver,
            "type": "crossover",
            "name": self.name,
        })
    }
}

/// The word of a kind in a runner's path (`steam-bridge/<kind>/runners`).
fn kind_dir(kind: RunnerKind) -> &'static str {
    match kind {
        RunnerKind::Drm => "drm",
        RunnerKind::Overlay => "overlay",
    }
}

/// `isValidDrmRunner`: whether `runner` is exactly the layout of a `kind` runner's clone.
pub fn is_valid_drm_runner(runner: &DrmBridgeRunner, kind: RunnerKind) -> bool {
    let fields = [
        &runner.crossover_build,
        &runner.runner_dir,
        &runner.cx_root,
        &runner.wrapper_bin,
        &runner.wineloader_bin,
        &runner.wineserver_bin,
        &runner.windows_dll_dir,
        &runner.unix_dll_dir,
    ];
    if fields
        .iter()
        .any(|field| field.is_empty() || field.chars().any(is_control))
    {
        return false;
    }
    let cx_root = runner.cx_root.as_str();
    if !cx_root.starts_with('/') {
        return false;
    }
    // `/steam-bridge/(drm|overlay)/runners/crossover-<build>/CrossOver$`, anywhere in the path.
    let Some((head, build)) = cx_root
        .strip_suffix("/CrossOver")
        .and_then(|base| base.rsplit_once("/crossover-"))
    else {
        return false;
    };
    let Some(layout) = head.strip_suffix("/runners") else {
        return false;
    };
    let in_kind_dir = layout
        .strip_suffix(kind_dir(kind))
        .is_some_and(|before| before.ends_with("/steam-bridge/"));
    if !in_kind_dir || !is_crossover_build(build) || build != runner.crossover_build {
        return false;
    }
    let under = |segments: &[&str]| join_normalised(cx_root, segments);
    runner.runner_dir == dirname(cx_root)
        && runner.wrapper_bin == under(&["bin", "wine"])
        && runner.wineloader_bin == under(&["bin", "wineloader"])
        && runner.wineserver_bin == under(&["bin", "wineserver"])
        && runner.windows_dll_dir == under(&["lib", "wine", "x86_64-windows"])
        && runner.unix_dll_dir == under(&["lib", "wine", "x86_64-unix"])
}

/// `drmRunnerWineInstallation` for the `bin/wine+CX_BOTTLE` form: the wine installation of a valid runner, `None` for an
/// invalid one.
pub fn drm_runner_wine_installation(
    runner: &DrmBridgeRunner,
    kind: RunnerKind,
) -> Option<RunnerWine> {
    if !is_valid_drm_runner(runner, kind) {
        return None;
    }
    let label = match kind {
        RunnerKind::Overlay => "overlay",
        RunnerKind::Drm => "DRM",
    };
    Some(RunnerWine {
        bin: runner.wrapper_bin.clone(),
        wineserver: runner.wineserver_bin.clone(),
        name: format!(
            "CrossOver {} (GameLib {label} runner)",
            runner.crossover_build
        ),
    })
}

/// `getDrmBridgeBottleSettings` as a registry entry: the stock bridge-bottle settings of `app_id` with the runner's wine,
/// ready for [`RunnerRegistry::set`](crate::head::settings::RunnerRegistry::set). `Err` is a fixed word: an app id that is
/// not a Steam app id, a runner that is not valid for `kind`, or settings that cannot be read as game settings.
pub fn drm_runner_entry(
    source: &dyn SettingsSource,
    app_id: &str,
    runner: &DrmBridgeRunner,
    kind: RunnerKind,
) -> Result<RunnerEntry, &'static str> {
    let mut settings = stock_bridge_bottle_settings(source, app_id)?;
    let wine = drm_runner_wine_installation(runner, kind).ok_or(BAD_RUNNER)?;
    settings["wineVersion"] = wine.to_value();
    let view: GameSettingsView =
        serde_json::from_value(settings).map_err(|_| SETTINGS_UNREADABLE)?;
    Ok(RunnerEntry {
        kind,
        settings: view,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_engine::engines::NonCrossoverEngine;

    fn runner(kind: &str, build: &str) -> DrmBridgeRunner {
        let dir = format!("/h/GameLib/steam-bridge/{kind}/runners/crossover-{build}");
        DrmBridgeRunner {
            crossover_build: build.to_string(),
            runner_dir: dir.clone(),
            cx_root: format!("{dir}/CrossOver"),
            wrapper_bin: format!("{dir}/CrossOver/bin/wine"),
            wineloader_bin: format!("{dir}/CrossOver/bin/wineloader"),
            wineserver_bin: format!("{dir}/CrossOver/bin/wineserver"),
            windows_dll_dir: format!("{dir}/CrossOver/lib/wine/x86_64-windows"),
            unix_dll_dir: format!("{dir}/CrossOver/lib/wine/x86_64-unix"),
        }
    }

    struct Stock;

    impl SettingsSource for Stock {
        fn global_settings(&self) -> Value {
            json!({
                "wineVersion": { "bin": "/g/wine", "name": "Global", "type": "wine", "wineserver": "/g/wineserver" },
                "winePrefix": "/prefix/global",
                "enviromentOptions": [{ "key": "K", "value": "v" }],
            })
        }
        fn crossover_wine(&self, label: &str) -> Option<Value> {
            Some(
                json!({ "bin": "/cx/bin/wine", "name": label, "type": "crossover", "wineserver": "/cx/bin/wineserver" }),
            )
        }
        fn engine_selection(&self, _app_id: &str) -> Option<NonCrossoverEngine> {
            None
        }
        fn fallback_settings(&self, _b: &str, _e: &NonCrossoverEngine, base: &Value) -> Value {
            base.clone()
        }
    }

    #[test]
    fn a_runner_is_valid_only_for_its_own_kind_and_layout() {
        let drm = runner("drm", "26.3.0.39832");
        assert!(is_valid_drm_runner(&drm, RunnerKind::Drm));
        assert!(!is_valid_drm_runner(&drm, RunnerKind::Overlay));
        let overlay = runner("overlay", "26.3.0.39832");
        assert!(is_valid_drm_runner(&overlay, RunnerKind::Overlay));
        assert!(!is_valid_drm_runner(&overlay, RunnerKind::Drm));
        let mut other = drm.clone();
        other.crossover_build = "26.2.0.1".to_string();
        assert!(!is_valid_drm_runner(&other, RunnerKind::Drm));
        let mut moved = drm.clone();
        moved.wrapper_bin = format!("{}/bin/wine64", drm.cx_root);
        assert!(!is_valid_drm_runner(&moved, RunnerKind::Drm));
        let mut ctl = drm;
        ctl.unix_dll_dir.push('\n');
        assert!(!is_valid_drm_runner(&ctl, RunnerKind::Drm));
    }

    #[test]
    fn the_runner_swaps_the_wine_of_the_stock_settings_and_nothing_else() {
        let entry = drm_runner_entry(
            &Stock,
            "219990",
            &runner("drm", "26.3.0.39832"),
            RunnerKind::Drm,
        )
        .expect("a DRM runner entry");
        assert_eq!(entry.kind, RunnerKind::Drm);
        let wine = serde_json::to_value(&entry.settings.wine_version).expect("a wine value");
        assert_eq!(
            wine["bin"],
            "/h/GameLib/steam-bridge/drm/runners/crossover-26.3.0.39832/CrossOver/bin/wine"
        );
        assert_eq!(wine["type"], "crossover");
        assert_eq!(wine["name"], "CrossOver 26.3.0.39832 (GameLib DRM runner)");
        assert_eq!(
            entry.settings.wine_crossover_bottle,
            "GameLibSteamBridge-219990"
        );
        assert_eq!(entry.settings.wine_prefix, "/prefix/global");
        assert_eq!(entry.settings.environment_options.len(), 1);
    }

    #[test]
    fn a_bad_app_id_or_runner_builds_no_entry() {
        let ok = runner("drm", "26.3.0.39832");
        assert!(drm_runner_entry(&Stock, "abc", &ok, RunnerKind::Drm).is_err());
        assert_eq!(
            drm_runner_entry(&Stock, "219990", &ok, RunnerKind::Overlay).err(),
            Some(BAD_RUNNER)
        );
    }
}
