//! The launch op's input, as the head builds it (97-10, `buildBridgeLaunchOpInput` of `bridgeLaunchOp.ts`).
//!
//! The op takes the launch's prepared inputs as data (96.2 plan-time decision Q1, D-06). [`LaunchParts`] is what the head
//! holds of them, in typed form; [`LaunchParts::to_value`] is the wire object the TypeScript builder made, and
//! [`build_launch_input`] decodes it through [`decode_launch_input`], the strict, bounded decode the op itself runs, so a
//! head that builds something the op would refuse learns it where it built it.
//!
//! Nothing here decides anything: no I/O, no clock, no module state.
//!
//! It derives no formatting trait (T-28-04): [`LaunchParts`] holds paths, and so does the input it builds.

use std::path::{Path, PathBuf};

use gamelib_wine::wine_cmd::env::GameSettingsView;
use serde_json::{json, Value};

use super::known_fixes::settings_value;
use crate::bottle::BottleFacts;
use crate::session::launch::{decode_launch_input, LaunchInput, LAUNCH_ERR_WORD};
use crate::session::reactions::ReactionPlan;

/// The helper-side parts: only a launch that has a helper has them (`BridgeLaunchHelperParts`).
pub struct HelperParts {
    /// Every placed shim; the op places a cfg copy beside each.
    pub shim_paths: Vec<String>,
    /// The known fix's cfg lines (`fix.<feature>=<value>`).
    pub fix_lines: Vec<String>,
    /// The shim's interface-version pool as `(family, version)`, in the order the cfg writes them.
    pub interface_versions: Vec<(String, String)>,
}

/// One member per `LaunchInput` member the head produces, in the shapes the head holds them (`BridgeLaunchOpParts`).
pub struct LaunchParts {
    pub app_id: String,
    /// The launch is offline.
    pub offline: bool,
    /// The game's title, for a dialog.
    pub title: String,
    /// The exe to launch, after any known-fix override.
    pub exe_path: String,
    /// The game's install root; `None` and empty both mean "none resolved" (then no monitor and no deadline).
    pub install_root: Option<String>,
    /// The helper-side parts, `None` for a launch with no helper.
    pub helper: Option<HelperParts>,
    /// The final launch settings (the wine command's settings).
    pub settings: GameSettingsView,
    /// The settings the shared-redist step runs under (the head's settings before the known fixes).
    pub redist_settings: GameSettingsView,
    /// The wine command's parts, before the without-Steam arm's extra args.
    pub command_parts: Vec<String>,
    /// The folder the wine command starts in.
    pub start_folder: String,
    /// The 96.1 facts of the app's bottle.
    pub facts: BottleFacts,
    /// The without-Steam arm: its extra args, which the op appends after the command parts. `None` is not that arm.
    pub without_steam: Option<Vec<String>>,
    /// The DRM-mode arm.
    pub drm: bool,
    /// The overlay arm: the shim lines the launch log holds. `None` is no overlay.
    pub overlay: Option<Vec<String>>,
    /// The launch's wine log path, or nothing for a launch with none.
    pub wine_log: Option<String>,
    /// The DRM arm's trace file (`GAMELIB_DRM_TRACE_FILE`). Head-internal: it is not on the wire, so `steambridge_launch`
    /// and the IPC contract are unchanged (see [`LaunchParts::to_value`]); 97.2's session reactions relog it.
    pub drm_trace: Option<PathBuf>,
}

impl LaunchParts {
    /// The `steambridge_launch` payload for these parts. Pure: the same parts always give the same object.
    pub fn to_value(&self) -> Value {
        let helper = self.helper.as_ref().map(|helper| {
            json!({
                "shimPaths": helper.shim_paths,
                "fixLines": helper.fix_lines,
                "interfaceVersions": helper
                    .interface_versions
                    .iter()
                    .map(|(family, version)| json!({ "family": family, "version": version }))
                    .collect::<Vec<_>>(),
            })
        });
        let mut command_parts = self.command_parts.clone();
        if let Some(extra) = &self.without_steam {
            command_parts.extend(extra.iter().cloned());
        }
        let install_root = match self.install_root.as_deref() {
            None | Some("") => Value::Null,
            Some(root) => json!(root),
        };
        json!({
            "appId": self.app_id,
            "offline": self.offline,
            "title": self.title,
            "exePath": self.exe_path,
            "installRoot": install_root,
            "helper": helper,
            "settings": settings_value(&self.settings),
            "redistSettings": settings_value(&self.redist_settings),
            "commandParts": command_parts,
            "startFolder": self.start_folder,
            "facts": {
                "protectedNames": self.facts.protected_names,
                "drmRunnerBinDir": self.facts.drm_runner_bin_dir,
                "registeredWineserverBin": self.facts.registered_wineserver_bin,
                "hintWineBins": self.facts.hint_wine_bins,
            },
            "arms": {
                "withoutSteam": self.without_steam.is_some(),
                "drm": self.drm,
                "overlay": self.overlay.is_some(),
            },
            "wineLog": self.wine_log.as_ref().map(|path| json!({ "path": path })),
            "overlayShimLines": self.overlay.clone().unwrap_or_default(),
        })
    }

    /// The reactions' plan for these parts (`BridgeSessionArms`): the DRM trace, whether the overlay arm is set and whether
    /// this is the without-Steam arm. A plain bridge launch (no arm set) gets the default plan, which reacts to nothing.
    ///
    /// `launch_started_ms` is wall time in Unix milliseconds the caller takes just before the launch (RESEARCH A6), for the
    /// attach watch's console-log match; it is not the session clock. Only an in-process caller hands the plan to the op
    /// (`LaunchInput::plan`); it is never on the wire.
    pub fn reaction_plan(&self, launch_started_ms: i64) -> ReactionPlan {
        let overlay = self.overlay.is_some();
        let without_steam = self.without_steam.is_some();
        if self.drm_trace.is_none() && !overlay && !without_steam {
            return ReactionPlan::default();
        }
        ReactionPlan {
            drm_trace: self.drm_trace.clone(),
            overlay,
            without_steam,
            launch_started_ms,
        }
    }
}

/// The input the op runs for `parts`: the wire object ([`LaunchParts::to_value`]) through the op's own strict decode. `Err`
/// is the op's fixed `steambridge_launch:bad-args` word, never a value (T-28-04).
pub fn build_launch_input(parts: &LaunchParts) -> Result<LaunchInput, String> {
    decode_launch_input(&[parts.to_value()])
}

/// The input the op would run for `parts`, with the op's two checks in the op's order: the strict decode
/// ([`build_launch_input`]) and then the path check ([`LaunchInput::within_paths`]) over the session context's `home` and
/// `app_folder`. The in-process head refuses exactly what the wire op refuses (WR-01, D-11). `Err` is the op's fixed
/// `steambridge_launch:bad-args` word for either, never a path (T-28-04).
pub fn build_confined_launch_input(
    parts: &LaunchParts,
    home: &Path,
    app_folder: &Path,
) -> Result<LaunchInput, String> {
    let input = build_launch_input(parts)?;
    if !input.within_paths(home, app_folder) {
        return Err(format!("{LAUNCH_ERR_WORD}:bad-args"));
    }
    Ok(input)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> GameSettingsView {
        serde_json::from_value(json!({
            "wineVersion": { "bin": "/cx/wine", "name": "CX", "type": "crossover", "wineserver": "/cx/wineserver" },
            "wineCrossoverBottle": "GameLibSteamBridge-206060",
            "enviromentOptions": [],
        }))
        .expect("settings decode")
    }

    fn parts() -> LaunchParts {
        LaunchParts {
            app_id: "206060".to_string(),
            offline: false,
            title: "Fixture".to_string(),
            exe_path: "/g/Game.exe".to_string(),
            install_root: Some(String::new()),
            helper: None,
            settings: settings(),
            redist_settings: settings(),
            command_parts: vec!["/g/Game.exe".to_string()],
            start_folder: "/g".to_string(),
            facts: BottleFacts::default(),
            without_steam: None,
            drm: false,
            overlay: None,
            wine_log: None,
            drm_trace: None,
        }
    }

    #[test]
    fn the_drm_trace_is_not_on_the_wire() {
        let mut with = parts();
        with.drm_trace = Some(PathBuf::from("/app/steam-bridge/drm/trace/206060-1.log"));
        assert_eq!(with.to_value(), parts().to_value());
    }

    #[test]
    fn a_launch_with_no_arm_has_the_default_reaction_plan() {
        let plan = parts().reaction_plan(1_700_000_000_000);
        assert!(!plan.overlay && !plan.without_steam && plan.drm_trace.is_none());
        assert_eq!(plan.launch_started_ms, 0);
    }

    #[test]
    fn the_reaction_plan_follows_the_arms_and_carries_the_wall_time() {
        let mut p = parts();
        p.overlay = Some(Vec::new());
        p.without_steam = Some(vec!["-windowed".to_string()]);
        p.drm_trace = Some(PathBuf::from("/app/steam-bridge/drm/trace/206060-1.log"));
        let plan = p.reaction_plan(1_700_000_000_000);
        assert!(plan.overlay && plan.without_steam);
        assert_eq!(
            plan.drm_trace,
            Some(PathBuf::from("/app/steam-bridge/drm/trace/206060-1.log"))
        );
        assert_eq!(plan.launch_started_ms, 1_700_000_000_000);
        // One arm alone is a plan too.
        let mut overlay_only = parts();
        overlay_only.overlay = Some(Vec::new());
        let plan = overlay_only.reaction_plan(5);
        assert!(plan.overlay && !plan.without_steam && plan.drm_trace.is_none());
    }

    #[test]
    fn an_empty_install_root_is_none_and_the_arms_follow_the_parts() {
        let value = parts().to_value();
        assert_eq!(value["installRoot"], Value::Null);
        assert_eq!(
            value["arms"],
            json!({ "withoutSteam": false, "drm": false, "overlay": false })
        );
        assert_eq!(value["wineLog"], Value::Null);
    }

    #[test]
    fn the_without_steam_args_follow_the_command_parts() {
        let mut p = parts();
        p.without_steam = Some(vec!["-windowed".to_string()]);
        let value = p.to_value();
        assert_eq!(value["commandParts"], json!(["/g/Game.exe", "-windowed"]));
        assert_eq!(value["arms"]["withoutSteam"], json!(true));
    }

    #[test]
    fn the_built_value_decodes_through_the_ops_own_decode() {
        assert!(build_launch_input(&parts()).is_ok());
        let mut bad = parts();
        bad.app_id = "not-a-number".to_string();
        assert_eq!(
            build_launch_input(&bad).err().as_deref(),
            Some("steambridge_launch:bad-args")
        );
    }

    #[test]
    fn a_confined_input_accepts_a_crossover_global_wine_prefix_and_refuses_a_foreign_one_on_a_prefix_wine(
    ) {
        let home = std::path::Path::new("/home/player");
        let app_folder = std::path::Path::new("/app");
        let global = home.join("Games/GameLib/Prefixes/shared");
        let own = gamelib_steaminstall::bridge_facts::bottle_dir(home, "GameLibSteamBridge-206060");
        let with_wine = |kind: &str, prefix: &std::path::Path| {
            let mut p = parts();
            let mut value = settings_value(&p.settings);
            value["wineVersion"]["type"] = json!(kind);
            value["winePrefix"] = json!(prefix.to_string_lossy());
            p.settings = serde_json::from_value(value).expect("settings decode");
            p
        };
        // The stock CrossOver shape with the stored global prefix: the prefix is inert there.
        assert!(
            build_confined_launch_input(&with_wine("crossover", &global), home, app_folder).is_ok()
        );
        // A prefix-reading wine must name the game's own bottle folder.
        let bad = Some("steambridge_launch:bad-args".to_string());
        assert_eq!(
            build_confined_launch_input(&with_wine("wine", &global), home, app_folder).err(),
            bad
        );
        assert!(build_confined_launch_input(&with_wine("wine", &own), home, app_folder).is_ok());
        // A wine log outside the trace roots is the same refusal.
        let mut logged = with_wine("crossover", &global);
        logged.wine_log = Some("/tmp/206060-5.wine.log".to_string());
        assert_eq!(
            build_confined_launch_input(&logged, home, app_folder).err(),
            bad
        );
    }
}
