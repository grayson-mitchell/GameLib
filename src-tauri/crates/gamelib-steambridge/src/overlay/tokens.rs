//! The overlay's `CX_ENV` tokens, env values and env merge (`overlayLaunch.ts`, Phase 60 plan 07, ported in 97.2-01).
//!
//! The tokens inject the Steam overlay into a bridged game: `DYLD_INSERT_LIBRARIES` (the GameLib shim first, then Mac
//! Steam's own loader and renderer, then the optional input module or, beside a dev probe, the probe dylib) plus the game's
//! ids. A path becomes a library the game loads, so every path is checked before it is joined (T-97.2-01): absolute, with no
//! control character, no `'` (it would close the quoted `CX_ENV` value) and no `:` (it would split `DYLD_INSERT_LIBRARIES`).
//!
//! **One value builder.** [`overlay_env_values`] builds the values once; [`build_overlay_cx_tokens`] quotes three of them
//! for a `CX_ENV` entry (the CrossOver route, D-12) and [`build_overlay_env_vars`] hands them over plain for the fallback
//! engine, which ignores `CX_ENV` (D-07), so the two routes cannot drift.
//!
//! **One `CX_ENV` merge.** [`append_cx_env_tokens`] is the only place a token list is joined onto a `CX_ENV` entry; the DRM
//! launch environment (`drm::env`) calls it too, so the TCP route and the DRM route (D-05) merge the same way.
//!
//! Held to the `overlay_pure` goldens recorded from the TypeScript. Nothing here reads the process environment.

use gamelib_wine::wine_cmd::env::EnvEntry;

use super::input_fix::{is_valid_release_experiment, OverlayProbe};
use super::notice::{overlay_step_error, OverlayStep, OverlayStepError};
use crate::drm::mode::is_control;
use crate::drm::paths::join_normalised;

/// `appendCxEnvTokens`: the tokens joined onto the one `CX_ENV` entry (the first, under any case), which moves last
/// under its canonical name. A token whose quoted value holds a second quote is refused: it could close the value early.
///
/// The refusal is the TypeScript's own check, kept exactly (97.2 research, Pitfall 6): for a token with no quote it has no
/// observable effect, so it is not a defect to fix.
pub fn append_cx_env_tokens(env: &[EnvEntry], tokens: &[String]) -> Option<Vec<EnvEntry>> {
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

/// `safePath`: a path that may go into `DYLD_INSERT_LIBRARIES` and a quoted `CX_ENV` value: not empty, absolute, with no
/// control character (U+0000 to U+001F, U+007F), no `'` and no `:`.
pub fn safe_path(path: &str) -> bool {
    !path.is_empty()
        && path.starts_with('/')
        && !path.chars().any(is_control)
        && !path.contains('\'')
        && !path.contains(':')
}

/// What [`overlay_env_values`] builds from (`OverlayEnvArgs`). The caller passes the shim and Steam paths (nothing here
/// reaches for a path of its own).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayEnvArgs {
    /// One to ten digits.
    pub app_id: String,
    /// GameLib's `overlay_shim.dylib`.
    pub shim_path: String,
    /// The GameLib `overlay_cmdtab.dylib`, inserted between the shim and Steam's loader: its hook only sees the events Steam
    /// keeps when it is installed before Steam's. An unsafe value is dropped without an error, as the input module is.
    pub cmdtab_path: Option<String>,
    /// Mac Steam's `Contents/MacOS` folder, which holds `steamloader.dylib` and `gameoverlayrenderer.dylib`.
    pub steam_bin_dir: String,
    /// The GameLib `overlay_input.dylib`, inserted after the renderer. An unsafe value, or any value beside a probe (WR-02),
    /// is dropped without an error: it never fails a launch.
    pub input_module_path: Option<String>,
    /// The dev input probe (60-11). An unsafe one is dropped so a diagnostic can never fail the overlay.
    pub probe: Option<OverlayProbe>,
}

/// `^[0-9]{1,10}$`.
fn is_app_id(text: &str) -> bool {
    !text.is_empty() && text.len() <= 10 && text.bytes().all(|b| b.is_ascii_digit())
}

fn env_entry(key: &str, value: impl Into<String>) -> EnvEntry {
    EnvEntry {
        key: key.to_string(),
        value: value.into(),
    }
}

/// `overlayEnvValues`: the one value builder behind both routes, shim first. The error is the `env` step, with the
/// TypeScript's fixed cause (`invalid appId` or `unsafe overlay path`), which names no value (T-28-04).
pub fn overlay_env_values(args: &OverlayEnvArgs) -> Result<Vec<EnvEntry>, OverlayStepError> {
    if !is_app_id(&args.app_id) {
        return Err(overlay_step_error(OverlayStep::Env, "invalid appId"));
    }
    if !safe_path(&args.shim_path) || !safe_path(&args.steam_bin_dir) {
        return Err(overlay_step_error(OverlayStep::Env, "unsafe overlay path"));
    }
    let loader = join_normalised(&args.steam_bin_dir, &["steamloader.dylib"]);
    let renderer = join_normalised(&args.steam_bin_dir, &["gameoverlayrenderer.dylib"]);
    let probe = args
        .probe
        .as_ref()
        .filter(|p| safe_path(&p.dylib_path) && safe_path(&p.log_path));
    // 60-REVIEW WR-02: never beside the probe (they hook the same entry points and each would see the other as the caller,
    // not winemac.so).
    let input = match (probe, args.input_module_path.as_deref()) {
        (None, Some(path)) if safe_path(path) => Some(path),
        _ => None,
    };
    let mut dyld = args.shim_path.clone();
    if let Some(cmdtab) = args.cmdtab_path.as_deref().filter(|p| safe_path(p)) {
        dyld.push(':');
        dyld.push_str(cmdtab);
    }
    dyld.push_str(&format!(":{loader}:{renderer}"));
    if let Some(input) = input {
        dyld.push(':');
        dyld.push_str(input);
    }
    if let Some(probe) = probe {
        dyld.push(':');
        dyld.push_str(&probe.dylib_path);
    }
    let mut vars = vec![
        env_entry("DYLD_INSERT_LIBRARIES", dyld),
        env_entry("SteamOverlayGameId", args.app_id.as_str()),
        env_entry("SteamGameId", args.app_id.as_str()),
        env_entry("SteamAppId", args.app_id.as_str()),
    ];
    if let Some(probe) = probe {
        vars.push(env_entry(
            "GAMELIB_OVERLAY_PROBE_LOG",
            probe.log_path.as_str(),
        ));
        if let Some(experiment) = probe
            .experiment
            .as_deref()
            .filter(|e| is_valid_release_experiment(e))
        {
            vars.push(env_entry("GAMELIB_OVERLAY_RELEASE_EXPERIMENT", experiment));
        }
    }
    Ok(vars)
}

/// `buildOverlayCxTokens` (D-12): the values as `CX_ENV` tokens, shim first; the three path-like values are single-quoted
/// (`KEY='value'`), the rest are `KEY=value`. No GPU or OS gate (D-13).
pub fn build_overlay_cx_tokens(args: &OverlayEnvArgs) -> Result<Vec<String>, OverlayStepError> {
    Ok(overlay_env_values(args)?
        .into_iter()
        .map(|v| match v.key.as_str() {
            "DYLD_INSERT_LIBRARIES"
            | "GAMELIB_OVERLAY_PROBE_LOG"
            | "GAMELIB_OVERLAY_RELEASE_EXPERIMENT" => format!("{}='{}'", v.key, v.value),
            _ => format!("{}={}", v.key, v.value),
        })
        .collect())
}

/// `buildOverlayEnvVars` (D-07): the fallback-engine route, the same values as plain, unquoted env.
pub fn build_overlay_env_vars(args: &OverlayEnvArgs) -> Result<Vec<EnvEntry>, OverlayStepError> {
    overlay_env_values(args)
}

/// The keys of the values this module builds that replace a same-named entry of the env they are merged into.
const OVERLAY_ENV_KEYS: [&str; 5] = [
    "GAMELIB_OVERLAY_PROBE_LOG",
    "GAMELIB_OVERLAY_RELEASE_EXPERIMENT",
    "SteamOverlayGameId",
    "SteamGameId",
    "SteamAppId",
];

/// `mergeOverlayEnvVars`: merges overlay vars into an env list. Our Steam and probe keys replace same-key entries
/// (case-sensitive, as the TypeScript's). An existing `DYLD_INSERT_LIBRARIES` (a value written as `"..."` is unwrapped) is
/// kept, with ours first so the shim stays first. Pure; never mutates its input.
///
/// One difference from the TypeScript, in a case nothing reaches (every builder above answers a `DYLD_INSERT_LIBRARIES`):
/// the TypeScript dropped an existing `DYLD_INSERT_LIBRARIES` even from a `vars` that held none; here it is left alone, so
/// a merge never loses a library the caller put there. A unit test holds it; no golden records it.
pub fn merge_overlay_env_vars(env: &[EnvEntry], vars: &[EnvEntry]) -> Vec<EnvEntry> {
    let dyld_index = vars.iter().position(|v| v.key == "DYLD_INSERT_LIBRARIES");
    let mut existing_dyld = String::new();
    let mut rest: Vec<EnvEntry> = Vec::new();
    for entry in env {
        if entry.key == "DYLD_INSERT_LIBRARIES" && dyld_index.is_some() {
            let mut value = entry.value.as_str();
            if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
                value = &value[1..value.len() - 1];
            }
            if !value.is_empty() {
                if !existing_dyld.is_empty() {
                    existing_dyld.push(':');
                }
                existing_dyld.push_str(value);
            }
            continue;
        }
        if OVERLAY_ENV_KEYS.contains(&entry.key.as_str()) && vars.iter().any(|v| v.key == entry.key)
        {
            continue;
        }
        rest.push(entry.clone());
    }
    let mut out = rest;
    for (index, var) in vars.iter().enumerate() {
        let value = if Some(index) == dyld_index && !existing_dyld.is_empty() {
            format!("{}:{existing_dyld}", var.value)
        } else {
            var.value.clone()
        };
        out.push(EnvEntry {
            key: var.key.clone(),
            value,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(key: &str, value: &str) -> EnvEntry {
        env_entry(key, value)
    }

    fn args() -> OverlayEnvArgs {
        OverlayEnvArgs {
            app_id: "620".to_string(),
            shim_path: "/r/overlay_shim.dylib".to_string(),
            cmdtab_path: None,
            steam_bin_dir: "/s/MacOS".to_string(),
            input_module_path: None,
            probe: None,
        }
    }

    #[test]
    fn a_path_that_could_inject_a_library_is_not_safe() {
        for bad in [
            "",
            "rel/x.dylib",
            "/a'b",
            "/a:b",
            "/a\nb",
            "/a\u{7f}b",
            "/a\u{0}b",
        ] {
            assert!(!safe_path(bad), "{bad:?}");
        }
        assert!(safe_path("/a b/c (1)/d.dylib"));
    }

    #[test]
    fn the_tokens_and_the_vars_come_from_one_builder() {
        let mut a = args();
        a.input_module_path = Some("/r/overlay_input.dylib".to_string());
        let vars = build_overlay_env_vars(&a).expect("builds");
        let tokens = build_overlay_cx_tokens(&a).expect("builds");
        assert_eq!(vars.len(), tokens.len());
        assert_eq!(
            tokens[0],
            "DYLD_INSERT_LIBRARIES='/r/overlay_shim.dylib:/s/MacOS/steamloader.dylib:/s/MacOS/gameoverlayrenderer.dylib:/r/overlay_input.dylib'"
        );
        assert_eq!(tokens[1], "SteamOverlayGameId=620");
    }

    #[test]
    fn the_cmdtab_module_goes_before_steams_dylibs_and_an_unsafe_one_is_dropped() {
        let dyld = |cmdtab: &str| {
            let mut a = args();
            a.cmdtab_path = Some(cmdtab.to_string());
            overlay_env_values(&a).expect("builds")[0].value.clone()
        };
        assert_eq!(
            dyld("/r/overlay_cmdtab.dylib"),
            "/r/overlay_shim.dylib:/r/overlay_cmdtab.dylib:/s/MacOS/steamloader.dylib:/s/MacOS/gameoverlayrenderer.dylib"
        );
        assert_eq!(
            dyld("/r/a:b.dylib"),
            "/r/overlay_shim.dylib:/s/MacOS/steamloader.dylib:/s/MacOS/gameoverlayrenderer.dylib"
        );
    }

    #[test]
    fn an_unsafe_shim_is_refused_with_the_env_step() {
        let mut a = args();
        a.shim_path = "rel.dylib".to_string();
        let err = overlay_env_values(&a).expect_err("refused");
        assert_eq!(err.step, OverlayStep::Env);
        assert_eq!(err.cause, "unsafe overlay path");
    }

    #[test]
    fn a_merge_without_our_dyld_leaves_an_existing_one_alone() {
        let env = [e("DYLD_INSERT_LIBRARIES", "/x.dylib"), e("A", "1")];
        let vars = [e("SteamAppId", "620")];
        assert_eq!(
            merge_overlay_env_vars(&env, &vars),
            [
                e("DYLD_INSERT_LIBRARIES", "/x.dylib"),
                e("A", "1"),
                e("SteamAppId", "620")
            ]
        );
    }

    #[test]
    fn a_merge_keeps_an_existing_dyld_after_ours() {
        let env = [e("DYLD_INSERT_LIBRARIES", "\"/x.dylib\""), e("A", "1")];
        let vars = [e("DYLD_INSERT_LIBRARIES", "/ours.dylib")];
        assert_eq!(
            merge_overlay_env_vars(&env, &vars),
            [
                e("A", "1"),
                e("DYLD_INSERT_LIBRARIES", "/ours.dylib:/x.dylib")
            ]
        );
    }
}
