//! `getWineFlags` and `getWineFlagsArray` (`compatibility_layers.ts`): the `--wine`, `--no-wine` and
//! `--wrapper` flags a store runner (legendary today; GOG and Amazon in Phase 92) is handed to run a game
//! under a given wine. Replayed against `golden/wine_flags` (91.1-06), recorded from the TypeScript.
//!
//! The umu path and the umu test are `gamelib-wine`'s ([`umu_path`], [`umu_supported`]); this module holds no
//! second copy. The `--wrapper` string is plain concatenation, as in the TS (`<wrapper> "<bin>"
//! waitforexitandrun`, or `<wrapper> "<umu>"`), and goes to the runner as one argv element: it is not
//! shell-joined here, and the `shlex` crate is not involved (Pitfall 12; the npm-compatible
//! [`wrappers::join`](super::wrappers::join) is the join for a wrapper list).

use gamelib_engine::ctx::Platform;
use gamelib_wine::ctx::WineCtx;
use gamelib_wine::wine_cmd::command::{umu_path, umu_supported};
use gamelib_wine::wine_cmd::env::GameSettingsView;
use gamelib_wine::wine_cmd::WineHost;
use gamelib_wine::wine_cmd::WineKind;

/// Why no flags could be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WineFlagsError {
    /// `Path.parse(wineBin)` threw: the binary of a wine, toolkit or crossover install is not rooted
    /// (`Path is not valid`). Carries the binary as it was stored, quotes stripped.
    PathNotValid(String),
}

impl std::fmt::Display for WineFlagsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WineFlagsError::PathNotValid(bin) => write!(f, "Path is not valid: {bin}"),
        }
    }
}

impl std::error::Error for WineFlagsError {}

/// The `AllowedWineFlags` object, in the order the TS inserted its keys: each entry is a flag and its
/// value, `None` for a bare flag (`--no-wine`, which the TS held as `true`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WineFlags(pub Vec<(&'static str, Option<String>)>);

impl WineFlags {
    /// The value of `flag`: `None` when the flag is absent, `Some(None)` when it is a bare flag.
    pub fn get(&self, flag: &str) -> Option<Option<&str>> {
        self.0
            .iter()
            .find(|(f, _)| *f == flag)
            .map(|(_, v)| v.as_deref())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn set(&mut self, flag: &'static str, value: Option<String>) {
        match self.0.iter_mut().find(|(f, _)| *f == flag) {
            // An object key assigned twice keeps its first position.
            Some(entry) => entry.1 = value,
            None => self.0.push((flag, value)),
        }
    }
}

/// `path.parse(bin).root` is not empty: a rooted path. A POSIX path is rooted by a leading `/`; the
/// Windows rule also takes `\` and a drive letter.
fn is_rooted(bin: &str, platform: Platform) -> bool {
    if bin.starts_with('/') {
        return true;
    }
    if platform != Platform::Windows {
        return false;
    }
    let b = bin.as_bytes();
    bin.starts_with('\\') || (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
}

/// `getWineFlags`: the flags that run a game under the settings' wine. `wrapper` is the wrapper string, or
/// empty for none. An unknown wine type answers no flags.
pub fn get_wine_flags(
    ctx: &WineCtx,
    settings: &GameSettingsView,
    host: &WineHost,
    wrapper: &str,
) -> Result<WineFlags, WineFlagsError> {
    let wine = &settings.wine_version;
    // Fix for people with old config: a bin wrapped in single quotes loses every single quote.
    let wine_bin = if wine.bin.starts_with('\'') && wine.bin.ends_with('\'') {
        wine.bin.replace('\'', "")
    } else {
        wine.bin.clone()
    };
    let mut flags = WineFlags::default();
    match wine.kind {
        WineKind::Wine | WineKind::Toolkit | WineKind::Crossover => {
            if !is_rooted(&wine_bin, ctx.engine.platform) {
                return Err(WineFlagsError::PathNotValid(wine_bin));
            }
            flags.set("--wine", Some(wine_bin));
            if !wrapper.is_empty() {
                flags.set("--wrapper", Some(wrapper.to_string()));
            }
        }
        WineKind::Proton => {
            flags.set("--no-wine", None);
            flags.set(
                "--wrapper",
                Some(format!("{wrapper} \"{wine_bin}\" waitforexitandrun")),
            );
            if umu_supported(ctx, settings, host) {
                let prefix = if wrapper.is_empty() {
                    String::new()
                } else {
                    format!("{wrapper} ")
                };
                flags.set(
                    "--wrapper",
                    Some(format!(
                        "{prefix}\"{}\"",
                        umu_path(ctx, host).to_string_lossy()
                    )),
                );
            }
        }
    }
    Ok(flags)
}

/// `getWineFlagsArray`: [`get_wine_flags`] as an argv fragment, a bare flag alone and a valued flag
/// followed by its value.
pub fn get_wine_flags_array(
    ctx: &WineCtx,
    settings: &GameSettingsView,
    host: &WineHost,
    wrapper: &str,
) -> Result<Vec<String>, WineFlagsError> {
    let flags = get_wine_flags(ctx, settings, host, wrapper)?;
    let mut array = Vec::new();
    for (flag, value) in flags.0 {
        array.push(flag.to_string());
        if let Some(value) = value {
            array.push(value);
        }
    }
    Ok(array)
}
