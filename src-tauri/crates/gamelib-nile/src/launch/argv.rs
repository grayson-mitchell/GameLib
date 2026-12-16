//! The nile `launch` argv of a game (`nileLaunchCommandParts`, `runnerLaunchArgv.ts`) and what decides its parts: the known
//! fix's launch arguments, and the one warning for every source of an executable override nile cannot honour.
//!
//! nile 1.2.0's `launch` takes no executable option (quick 261128-r52): its own `fuel.json` `Main.Command` runs. So an
//! alternative executable the link names, the `targetExe` setting and a known fix's `exeOverride` are all ignored, and
//! the launch says so once ([`ignored_exe_warning`]). Nothing here puts an executable in the argv.
//!
//! The argv is `launch <wine flags> <the option's parameters, split> <launcherArgs, split> <app> [-- <known-fix args>
//! <the caller's args>]`. The literal `--` is what the TS wrote: nile forwards what follows it to the game, so no word of
//! it can be read as a nile option.

use gamelib_launch::builders::wrappers::split as shlex_split;
use gamelib_log::{Level, Prefix};
use serde::Deserialize;
use serde_json::Value;

use super::steps::LaunchError;
use crate::ctx::NileCtx;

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
    ctx: &NileCtx,
    app_name: &str,
    reply: Result<Value, LaunchError>,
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

/// The warning for the executable overrides nile ignores, or `None` when there is none. The sources are named in the TS
/// order: the link's alternative executable, the `targetExe` setting, the known fix's `exeOverride`.
pub fn ignored_exe_warning(
    launch_arguments: Option<&LaunchArguments>,
    settings: &Value,
    known_fix: &KnownFix,
) -> Option<String> {
    let mut sources: Vec<String> = Vec::new();
    if let Some(arguments) = launch_arguments.filter(|a| a.is_alt_exe()) {
        sources.push(format!(
            "the link's alternative executable ({})",
            arguments.executable.as_deref().unwrap_or("undefined")
        ));
    }
    if let Some(target) = settings
        .get("targetExe")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
    {
        sources.push(format!("the Alternative executable setting ({target})"));
    }
    if let Some(exe) = known_fix.exe_override.as_deref().filter(|e| !e.is_empty()) {
        sources.push(format!("the known fix's exeOverride ({exe})"));
    }
    if sources.is_empty() {
        return None;
    }
    Some(format!(
        "Ignoring {}: nile cannot launch a different executable, so the game's own executable runs",
        sources.join(" and ")
    ))
}

/// What the argv is decided from.
pub struct ArgvInputs<'a> {
    pub app_name: &'a str,
    /// `--wrapper ...` or the wine flags, already built (with `--wine-prefix` for a game under wine).
    pub wine_flags: Vec<String>,
    pub launch_arguments: Option<&'a LaunchArguments>,
    /// The launch settings (`launcherArgs`).
    pub settings: &'a Value,
    /// The known fix's launch arguments.
    pub known_fix_args: &'a [String],
    /// The arguments the caller passed, verbatim.
    pub caller_args: &'a [String],
}

/// `nileLaunchCommandParts`. A parameter list that does not split (an open quote) is the throw of the TS `shlex.split`.
pub fn launch_command_parts(inputs: ArgvInputs<'_>) -> Result<Vec<String>, LaunchError> {
    let ArgvInputs {
        app_name,
        wine_flags,
        launch_arguments,
        settings,
        known_fix_args,
        caller_args,
    } = inputs;
    let parameters = launch_arguments
        .filter(|arguments| arguments.carries_parameters())
        .and_then(|arguments| arguments.parameters.as_deref())
        .unwrap_or_default();
    let launcher_args = settings
        .get("launcherArgs")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let split = |text: &str| {
        shlex_split(text).map_err(|error| LaunchError::new(format!("Error: {}", error.message())))
    };
    let mut parts = vec!["launch".to_string()];
    parts.extend(wine_flags);
    parts.extend(split(parameters)?);
    parts.extend(split(launcher_args)?);
    parts.push(app_name.to_string());
    let tail: Vec<String> = known_fix_args
        .iter()
        .chain(caller_args.iter())
        .cloned()
        .collect();
    if !tail.is_empty() {
        parts.push("--".to_string());
        parts.extend(tail);
    }
    Ok(parts)
}
