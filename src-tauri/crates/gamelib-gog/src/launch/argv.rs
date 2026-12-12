//! The gogdl `launch` argv of a game (`games.ts:718-758,833-848`): which executable wins, which known-fix arguments
//! survive, which id the Cyberpunk REDmod launch runs, and what the words are handed on as. The words themselves are
//! built by 92-13's [`LaunchArgv`]; this module only decides its fields.
//!
//! Precedence of the executable: an alternative executable the user picked (`altExe`) beats the game's own `targetExe`
//! setting, which beats the known fix's `exeOverride`. gogdl forwards a literal `--` to the game, so a known-fix argument
//! that starts with `--` is dropped (gogdl could read it as its own option). The parameters and `launcherArgs` go on
//! unlexed: 92-13's lexer refuses an open quote with the fixed [`crate::command::ArgvRefusal`] text (T-92-133).

use gamelib_engine::jsutil::js_truthy;
use gamelib_log::{Level, Prefix};
use serde::Deserialize;
use serde_json::Value;

use crate::command::LaunchArgv;
use crate::ctx::GogCtx;

/// Cyberpunk 2077's product id.
pub const CYBERPUNK_APP: &str = "1423049311";
/// The id the modded Cyberpunk launch runs (the REDmod launcher task).
pub const CYBERPUNK_MODDED_APP: &str = "1597316373";

/// A launch option the renderer picked (`LaunchOption`): a plain list of parameters, a DLC or an alternative executable.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchArguments {
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub parameters: Option<String>,
    #[serde(default)]
    pub executable: Option<String>,
}

impl LaunchArguments {
    /// An alternative executable (`type: 'altExe'`).
    pub fn is_alt_exe(&self) -> bool {
        self.kind.as_deref() == Some("altExe")
    }

    /// `type === undefined || type === 'basic'`: the option's `parameters` are the extra arguments.
    pub fn carries_parameters(&self) -> bool {
        matches!(self.kind.as_deref(), None | Some("basic"))
    }
}

/// What the known fix asked for, narrowed (`settleKnownFixLaunchOverrides`): its launch arguments and executable.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownFix {
    pub launch_args: Vec<String>,
    pub exe_override: Option<String>,
}

/// `settleKnownFixLaunchOverrides`: the reply narrowed to the overrides to apply, or none (with a warning) when the call
/// failed or the reply was not the documented shape. A known fix never fails a launch.
pub fn settle_known_fix(
    ctx: &GogCtx,
    app_name: &str,
    reply: Result<Value, crate::launch::steps::LaunchError>,
) -> KnownFix {
    let label = format!("Known fix for '{app_name}'");
    let value = match reply {
        Ok(value) => value,
        Err(error) => {
            ctx.launch.log_sink.general(
                Prefix::Backend,
                Level::Warning,
                &format!(
                    "{label}: could not read launch overrides, ignoring.\n{}",
                    error.general
                ),
            );
            return KnownFix::default();
        }
    };
    match narrow(&value) {
        Some(fix) => fix,
        None => {
            ctx.launch.log_sink.general(
                Prefix::Backend,
                Level::Warning,
                &format!("{label}: launch overrides came back in an unexpected shape, ignoring."),
            );
            KnownFix::default()
        }
    }
}

/// `narrow(reply)` of `knownFixLaunchReply.ts`.
fn narrow(reply: &Value) -> Option<KnownFix> {
    let object = reply.as_object()?;
    let launch_args: Vec<String> = object
        .get("launchArgs")?
        .as_array()?
        .iter()
        .map(|arg| arg.as_str().map(str::to_string))
        .collect::<Option<_>>()?;
    match object.get("exeOverride") {
        None | Some(Value::Null) => Some(KnownFix {
            launch_args,
            exe_override: None,
        }),
        Some(Value::String(exe)) if !exe.is_empty() => Some(KnownFix {
            launch_args,
            exe_override: Some(exe.clone()),
        }),
        Some(_) => None,
    }
}

/// The executable and the arguments the known fix leaves once the user's own settings are weighed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resolved {
    /// `--override-exe`: an `altExe` option, else the game's `targetExe`, else the known fix's `exeOverride`.
    pub override_exe: Option<String>,
    /// The known fix's arguments with the `--`-prefixed ones dropped.
    pub known_fix_args: Vec<String>,
}

fn log_gog(ctx: &GogCtx, level: Level, text: &str) {
    ctx.launch.log_sink.general(Prefix::Gog, level, text);
}

/// Weighs the known fix against the user's own settings (`games.ts:718-758`), with the lines the TS logged on the way: the
/// precedence is altExe > targetExe > the known fix's exeOverride, and gogdl forwards a literal `--` to the game, so a
/// known-fix argument that starts with `--` is dropped (gogdl could read it as its own option).
pub fn reconcile_known_fix(
    ctx: &GogCtx,
    app_name: &str,
    launch_arguments: Option<&LaunchArguments>,
    settings: &Value,
    known_fix: KnownFix,
) -> Resolved {
    let target_exe = settings
        .get("targetExe")
        .filter(|v| js_truthy(v))
        .and_then(Value::as_str);
    let mut override_exe: Option<String> = match launch_arguments {
        Some(arguments) if arguments.is_alt_exe() => {
            Some(arguments.executable.clone().unwrap_or_default())
        }
        _ => target_exe.map(str::to_string),
    };
    if let Some(exe) = known_fix.exe_override {
        if override_exe.is_some() {
            log_gog(
                ctx,
                Level::Info,
                &format!(
                    "Known-fix exeOverride for {app_name} not used, the user's executable setting wins"
                ),
            );
        } else {
            override_exe = Some(exe);
        }
    }
    let known_fix_args: Vec<String> = known_fix
        .launch_args
        .into_iter()
        .filter(|arg| {
            if arg.starts_with("--") {
                log_gog(
                    ctx,
                    Level::Warning,
                    &format!(
                        "Known-fix launchArgs entry '{arg}' for {app_name} dropped, gogdl could read it as its own option"
                    ),
                );
                false
            } else {
                true
            }
        })
        .collect();
    Resolved {
        override_exe,
        known_fix_args,
    }
}

/// What the argv is decided from.
pub struct ArgvInputs<'a> {
    pub app_name: &'a str,
    pub install_path: &'a str,
    /// `install.platform`.
    pub platform: &'a str,
    /// `install.cyberpunk.modsEnabled`.
    pub mods_enabled: bool,
    pub launch_arguments: Option<&'a LaunchArguments>,
    /// The launch settings (`launcherArgs`).
    pub settings: &'a Value,
    pub resolved: Resolved,
    /// `--wrapper ...` or the wine flags, already built.
    pub wine_flags: Vec<String>,
    /// The arguments the caller passed, verbatim.
    pub caller_args: &'a [String],
}

/// The fields of the `gogdl launch` call (`games.ts:833-848`).
pub fn launch_argv(inputs: ArgvInputs<'_>) -> LaunchArgv {
    let ArgvInputs {
        app_name,
        install_path,
        platform,
        mods_enabled,
        launch_arguments,
        settings,
        resolved,
        wine_flags,
        caller_args,
    } = inputs;
    let launch_options = launch_arguments
        .filter(|arguments| arguments.carries_parameters())
        .and_then(|arguments| arguments.parameters.clone())
        .unwrap_or_default();
    let launcher_args = settings
        .get("launcherArgs")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    LaunchArgv {
        install_path: install_path.to_string(),
        override_exe: resolved.override_exe,
        app_id: if app_name == CYBERPUNK_APP && mods_enabled {
            CYBERPUNK_MODDED_APP.to_string()
        } else {
            app_name.to_string()
        },
        wine_flags,
        platform: platform.to_string(),
        launch_options,
        known_fix_args: resolved.known_fix_args,
        launcher_args,
        caller_args: caller_args.to_vec(),
        prefer_task: false,
    }
}
