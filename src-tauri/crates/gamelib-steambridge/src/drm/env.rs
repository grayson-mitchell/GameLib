//! The DRM launch environment and command parts (`gameDrmLaunch.ts` and the DRM arm of `gameBridgeWineLaunch.ts`, Phase
//! 97.1-03).
//!
//! The environment is what the patched `lsteamclient` and the helper `steam.exe` read: the trace file, the game's app id
//! and Mac Steam's client directory (which `lsteamclient.so` `dlopen`s `steamclient.dylib` from), the `--dll=` wrapper
//! argument that loads the genuine Valve client native and `lsteamclient` builtin, and an allowlisted `WINEDEBUG` for
//! diagnosis. The command parts are `[...wrapper args, <helper's C:\ path>, <game's C:\ path>]`: the helper starts the
//! game, so the game's own path is the `C:\` one the helper hands to `CreateProcessW`, never the `Z:` mapping.
//!
//! **One live form.** The TypeScript builder carried three launch forms and five channel choices; only
//! `DRM_LAUNCH_FORM = 'bin/wine+CX_BOTTLE'` with the `not-needed` library-path channel and the `dll-option` overrides
//! channel is ever used, so this builds that and only that. The raw `WINELOADER+WINEPREFIX` branches, the `env`, `cx_env`,
//! `registry` and `raw-only` channels are dead in the TypeScript (nothing selects them: assumption A7 of the 97.1
//! research) and are not ported; deleting them from the TypeScript is 97.3's.
//!
//! **Held to the goldens.** `drm_pure` records the composed launch (`buildDrmLaunchEnvironment`, then the allowlisted
//! `GAMELIB_DRM_WINEDEBUG`, then the command parts) from the TypeScript, and the replay holds this builder to it, refusals
//! included: a refusal answers the TypeScript's own cause word.
//!
//! **Stricter than the TypeScript in one way.** A helper or game path that is not a `C:\` path, or holds a control
//! character, is refused (`T-97.1-08`): the TypeScript took whatever the setup handed it, and nothing the setup builds
//! can fail this. No golden holds such an input, so the stricter answer is unit-tested here, not recorded.
//!
//! The builder reads no environment: the raw `GAMELIB_DRM_WINEDEBUG` value is an input.

use gamelib_wine::wine_cmd::env::EnvEntry;

use super::mode::{digits, is_control};
use super::trace::DRM_TRACE_ENV;

/// `DRM_DLL_OVERRIDES`: the genuine Valve `steamclient` loads native from its full `SteamClientDll64` path, and
/// `lsteamclient` loads builtin from the clone.
pub const DRM_DLL_OVERRIDES: &str = "steamclient=n;steamclient64=n;lsteamclient=b";

/// `DRM_DLLPATH_CHANNEL`: the library search path needs no setting (spike 56-01).
pub const DRM_DLLPATH_CHANNEL: &str = "not-needed";

/// `DRM_DLLOVERRIDES_CHANNEL`: the overrides ride the wrapper's `--dll=<overrides>` argument.
pub const DRM_DLLOVERRIDES_CHANNEL: &str = "dll-option";

/// `DRM_LAUNCH_FORM`: `bin/wine` with `CX_BOTTLE`, the one live form.
pub const DRM_LAUNCH_FORM: &str = "bin/wine+CX_BOTTLE";

/// `MAC_STEAM_CLIENT_SUBPATH`: under the user's home, the directory holding Mac Steam's `steamclient.dylib`, which
/// `lsteamclient.so` `dlopen`s (spike 043 step 2).
pub const MAC_STEAM_CLIENT_SUBPATH: [&str; 7] = [
    "Library",
    "Application Support",
    "Steam",
    "Steam.AppBundle",
    "Steam",
    "Contents",
    "MacOS",
];

/// Every field of one DRM launch's environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrmEnvInput {
    /// One to ten digits.
    pub app_id: String,
    /// The trace file's absolute host path (`GAMELIB_DRM_TRACE_FILE`).
    pub trace_file: String,
    /// Mac Steam's `Contents/MacOS` directory (`STEAM_COMPAT_CLIENT_INSTALL_PATH`), absolute.
    pub mac_steam_client_dir: String,
    /// The bottle's `drive_c/Program Files (x86)/Steam` host directory: absolute, no `:`.
    pub steam_dir_host: String,
    /// The runner clone's `lib/wine/x86_64-windows` directory: absolute, no `:`.
    pub windows_dll_dir: String,
    /// The runner clone's `lib/wine/x86_64-unix` directory: absolute, no `:`.
    pub unix_dll_dir: String,
    /// The launch settings' own environment, in order; the DRM entries replace a key of the same name in any case.
    pub base: Vec<EnvEntry>,
    /// The overlay's `CX_ENV` tokens (`NAME='value'`), merged beside the DRM ones. Empty when there is no overlay.
    pub overlay_tokens: Vec<String>,
    /// The raw `GAMELIB_DRM_WINEDEBUG` value, `None` when unset. Only an allowlisted value reaches the environment.
    pub wine_debug: Option<String>,
    /// The helper's Windows path (`DRM_HELPER_WIN`), the first thing the wine command runs after the wrapper arguments.
    pub helper_win_path: String,
    /// The game's `C:\` path ([`drm_bottle_win_path`]), handed to the helper.
    pub game_win_path: String,
}

/// What the wine command runs with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrmLaunchEnv {
    /// The launch environment, in order: the base minus any key the DRM entries replace, the DRM entries, `CX_ENV` when
    /// the overlay has tokens, then `WINEDEBUG` when allowlisted.
    pub env: Vec<EnvEntry>,
    /// The wrapper's own arguments: `--dll=steamclient=n;steamclient64=n;lsteamclient=b`.
    pub wrapper_args: Vec<String>,
    /// `[...wrapper_args, helper_win_path, game_win_path]`.
    pub command_parts: Vec<String>,
}

/// `drmBottleWinPath`: the game's `C:\` path for a host path under the bottle's `drive_c`. `None` for a path outside it,
/// for `drive_c` itself, and for a path with a control character. The helper passes the string to `CreateProcessW`
/// verbatim, so it is the `C:\` path, never the `Z:` mapping.
///
/// Both arguments must be absolute: a relative one answers `None`, where the TypeScript resolved it against the process's
/// working directory (the setup only ever passes absolute paths, and no golden holds a relative one). The paths are
/// resolved lexically (`.` and `..` and repeated slashes), as `path.resolve` does, so a folder named `..x` stays inside
/// and `../g.exe` does not.
pub fn drm_bottle_win_path(bottle_dir: &str, host_path: &str) -> Option<String> {
    if bottle_dir.chars().any(is_control) || host_path.chars().any(is_control) {
        return None;
    }
    let mut drive_c = resolve_absolute(bottle_dir)?;
    drive_c.push("drive_c");
    let host = resolve_absolute(host_path)?;
    if host.len() <= drive_c.len() || !host.starts_with(&drive_c) {
        return None;
    }
    Some(format!("C:\\{}", host[drive_c.len()..].join("\\")))
}

/// The components of an absolute POSIX path, resolved lexically; `None` for a relative one.
fn resolve_absolute(path: &str) -> Option<Vec<&str>> {
    if !path.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    Some(parts)
}

/// `drmWineDebugFromEnv`: the `GAMELIB_DRM_WINEDEBUG` value when it is one to 200 characters of `A-Za-z0-9_+-,.` (the
/// `WINEDEBUG` channel list, T-56-20-01), else `None`: a value with a space or a quote is ignored, never repaired.
pub fn drm_wine_debug_from_env(value: Option<&str>) -> Option<String> {
    let value = value?;
    let allowed =
        |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'-' | b',' | b'.');
    (!value.is_empty() && value.len() <= 200 && value.bytes().all(allowed))
        .then(|| value.to_string())
}

/// A host path the way the builder wants it: absolute, with no control character.
fn host_path_ok(value: &str) -> bool {
    value.starts_with('/') && !value.chars().any(is_control)
}

/// The key `name` in `env` under any case, replaced by (or added as) `name=value`, last.
fn set_key(env: &mut Vec<EnvEntry>, key: &str, value: &str) {
    let lower = key.to_lowercase();
    env.retain(|e| e.key.to_lowercase() != lower);
    env.push(EnvEntry {
        key: key.to_string(),
        value: value.to_string(),
    });
}

/// `appendCxEnvTokens`: the tokens joined onto the one `CX_ENV` entry (the first, under any case), which moves last
/// under its canonical name. A token whose quoted value holds a second quote is refused: it could close the value early.
fn append_cx_env_tokens(env: &[EnvEntry], tokens: &[String]) -> Option<Vec<EnvEntry>> {
    let quoted_twice = |token: &String| {
        let start = token.find('\'').map_or(0, |i| i + 1);
        let mut inner = token[start..].chars();
        inner.next_back();
        inner.as_str().contains('\'')
    };
    if tokens.iter().any(quoted_twice) {
        return None;
    }
    let idx = env.iter().position(|e| e.key.to_uppercase() == "CX_ENV");
    let existing = idx.map_or("", |i| env[i].value.as_str());
    let joined = tokens.join(" ");
    let value = if existing.is_empty() {
        joined
    } else {
        format!("{existing} {joined}")
    };
    let mut out: Vec<EnvEntry> = env
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != idx)
        .map(|(_, e)| e.clone())
        .collect();
    out.push(EnvEntry {
        key: "CX_ENV".to_string(),
        value,
    });
    Some(out)
}

/// `buildDrmLaunchEnvironment` for the one live form, plus the allowlisted `WINEDEBUG` and the command parts the launch
/// builds from it (`gameBridgeWineLaunch.ts`). The error is the TypeScript's own cause word (`invalid DRM launch input:
/// <field>`), fixed text that names a field and never a value (T-28-04).
///
/// The checks run in the TypeScript's order: the app id, the five host paths (absolute, no control character), then no
/// `:` in the three directories (the library search path is `:`-separated), then the environment is built; the overlay
/// tokens come last. The two Windows paths are checked after, which is stricter than the TypeScript (see the module doc).
pub fn build_drm_launch_environment(input: &DrmEnvInput) -> Result<DrmLaunchEnv, &'static str> {
    if !digits(&input.app_id, 10) {
        return Err("invalid DRM launch input: appId");
    }
    let host_fields: [(&str, &str); 5] = [
        ("invalid DRM launch input: traceFile", &input.trace_file),
        (
            "invalid DRM launch input: macSteamClientDir",
            &input.mac_steam_client_dir,
        ),
        (
            "invalid DRM launch input: steamDirHost",
            &input.steam_dir_host,
        ),
        (
            "invalid DRM launch input: windowsDllDir",
            &input.windows_dll_dir,
        ),
        ("invalid DRM launch input: unixDllDir", &input.unix_dll_dir),
    ];
    for (cause, value) in host_fields {
        if !host_path_ok(value) {
            return Err(cause);
        }
    }
    for (cause, value) in host_fields[2..].iter().copied() {
        if value.contains(':') {
            return Err(cause);
        }
    }
    for (cause, value) in [
        (
            "invalid DRM launch input: helperWinPath",
            &input.helper_win_path,
        ),
        (
            "invalid DRM launch input: gameWinPath",
            &input.game_win_path,
        ),
    ] {
        if !value.starts_with("C:\\") || value.chars().any(is_control) {
            return Err(cause);
        }
    }

    let mut env = input.base.clone();
    set_key(&mut env, DRM_TRACE_ENV, &input.trace_file);
    set_key(&mut env, "SteamGameId", &input.app_id);
    set_key(&mut env, "SteamAppId", &input.app_id);
    set_key(
        &mut env,
        "STEAM_COMPAT_CLIENT_INSTALL_PATH",
        &input.mac_steam_client_dir,
    );
    if !input.overlay_tokens.is_empty() {
        env = append_cx_env_tokens(&env, &input.overlay_tokens)
            .ok_or("invalid DRM launch input: CX_ENV value")?;
    }
    if let Some(channels) = drm_wine_debug_from_env(input.wine_debug.as_deref()) {
        env.push(EnvEntry {
            key: "WINEDEBUG".to_string(),
            value: channels,
        });
    }
    let wrapper_args = vec![format!("--dll={DRM_DLL_OVERRIDES}")];
    let mut command_parts = wrapper_args.clone();
    command_parts.push(input.helper_win_path.clone());
    command_parts.push(input.game_win_path.clone());
    Ok(DrmLaunchEnv {
        env,
        wrapper_args,
        command_parts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> DrmEnvInput {
        DrmEnvInput {
            app_id: "219990".to_string(),
            trace_file: "/g/t.log".to_string(),
            mac_steam_client_dir: "/h/Steam/Contents/MacOS".to_string(),
            steam_dir_host: "/g/drive_c/Program Files (x86)/Steam".to_string(),
            windows_dll_dir: "/g/rt/x86_64-windows".to_string(),
            unix_dll_dir: "/g/rt/x86_64-unix".to_string(),
            base: vec![EnvEntry {
                key: "WINEESYNC".to_string(),
                value: "1".to_string(),
            }],
            overlay_tokens: Vec::new(),
            wine_debug: None,
            helper_win_path: "C:\\Program Files (x86)\\Steam\\steam.exe".to_string(),
            game_win_path: "C:\\Games\\g.exe".to_string(),
        }
    }

    #[test]
    fn a_windows_path_that_is_not_a_c_drive_path_is_refused() {
        for bad in [
            "Z:\\Users\\g.exe",
            "\\\\server\\g.exe",
            "/g/g.exe",
            "",
            "C:\\a\u{1}b.exe",
        ] {
            let mut i = input();
            i.game_win_path = bad.to_string();
            assert_eq!(
                build_drm_launch_environment(&i),
                Err("invalid DRM launch input: gameWinPath"),
                "{bad:?}"
            );
            let mut i = input();
            i.helper_win_path = bad.to_string();
            assert_eq!(
                build_drm_launch_environment(&i),
                Err("invalid DRM launch input: helperWinPath"),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn the_wrapper_argument_carries_the_overrides_and_leads_the_command() {
        let built = build_drm_launch_environment(&input()).expect("a valid input builds");
        assert_eq!(
            built.wrapper_args,
            ["--dll=steamclient=n;steamclient64=n;lsteamclient=b"]
        );
        assert_eq!(built.command_parts[0], built.wrapper_args[0]);
        assert_eq!(built.command_parts.len(), 3);
    }

    #[test]
    fn a_relative_bottle_or_host_path_has_no_windows_path() {
        assert_eq!(drm_bottle_win_path("b/x", "b/x/drive_c/g.exe"), None);
        assert_eq!(drm_bottle_win_path("/b/x", "drive_c/g.exe"), None);
        assert_eq!(
            drm_bottle_win_path("/b/x", "/b/x/drive_c/a/g.exe").as_deref(),
            Some("C:\\a\\g.exe")
        );
        assert_eq!(drm_bottle_win_path("/b/x", "/b/x/drive_c"), None);
        assert_eq!(drm_bottle_win_path("/b/x", "/b/x/drive_c/../g.exe"), None);
    }

    #[test]
    fn the_wine_debug_allowlist_takes_channel_lists_only() {
        assert_eq!(
            drm_wine_debug_from_env(Some("+loaddll,-all")).as_deref(),
            Some("+loaddll,-all")
        );
        let long = "a".repeat(201);
        for bad in ["", "a b", "a;b", "a\n", long.as_str()] {
            assert_eq!(drm_wine_debug_from_env(Some(bad)), None, "{bad:?}");
        }
        assert_eq!(drm_wine_debug_from_env(None), None);
    }
}
