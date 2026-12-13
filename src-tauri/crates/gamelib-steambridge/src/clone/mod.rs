//! The bridge's one clone core (Phase 97.1, D-07).
//!
//! The bridge runs a game under a clone of the installed CrossOver, and the DRM mode and the overlay each used to
//! carry their own copy of that clone's machinery in TypeScript. D-07 makes it one core in this module, with the two
//! modes as policies over it: the DRM policy patches the clone's `ntdll.dll` (97.1-01) and launches the game under
//! it; the overlay policy (97.2) injects the overlay shim. The core is filled plan by plan in 97.1, held at every step
//! to goldens recorded from the TypeScript (record before port, 95 D-03). From 97.1-05 on the DRM and overlay policies
//! are stated once, here, rather than once per mode.
//!
//! Built dark (D-13): nothing calls any of this live until the 97.3 cutover. The installed CrossOver is only read
//! (D-07): every write goes to a clone GameLib owns, never into `CrossOver.app`.
//!
//! Submodules:
//! - [`patch_table`] (97.1-01): the pinned ntdll patch rows, which are also the CrossOver allowlist (D-08), and the
//!   lookup that answers a row only for a listed build and its clean hash.
//! - [`ntdll_patch`] (97.1-01): the pure ntdll detour applier, bytes in and bytes out.
//! - [`ports`] (97.1-04): the one effect port, the five allowlisted tools.
//! - [`detect`] (97.1-04): the installed CrossOver's build and, for the DRM policy, its allowlist check.
//! - [`fs`] (97.1-04): the bounded hash, the regular-file stat, containment and the guarded removal.

use std::path::Path;

pub mod detect;
pub mod fs;
pub mod ntdll_patch;
pub mod patch_table;
pub mod ports;

use crate::drm::paths::{build_drm_paths, join_normalised};

pub(crate) use crate::drm::mode::is_crossover_build;

/// `CROSSOVER_BUILD_RE`: what a `CFBundleVersion` must look like to be a CrossOver build ([`is_crossover_build`] is the
/// matcher). Documentation of the pattern; the regex engine is not used for it.
pub const CROSSOVER_BUILD_RE: &str = r"^[0-9]{1,4}(\.[0-9]{1,6}){2,4}$";

/// The timeout of each tool the clone core runs, in milliseconds (`RUNNER_TIMEOUTS`). `cp` gets 900 s because the
/// `cp -R` fallback copies about 1 GB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunnerTimeouts {
    pub cp: u64,
    pub xattr: u64,
    pub codesign: u64,
    pub plutil: u64,
    pub ps: u64,
}

pub const RUNNER_TIMEOUTS: RunnerTimeouts = RunnerTimeouts {
    cp: 900_000,
    xattr: 180_000,
    codesign: 60_000,
    plutil: 15_000,
    ps: 15_000,
};

/// The five programs, as `run_tool` names them.
pub const TOOL_CP: &str = "/bin/cp";
pub const TOOL_XATTR: &str = "/usr/bin/xattr";
pub const TOOL_CODESIGN: &str = "/usr/bin/codesign";
pub const TOOL_PLUTIL: &str = "/usr/bin/plutil";
pub const TOOL_PS: &str = "/bin/ps";

/// The largest file of each kind the core hashes (`MAX_*_BYTES`). The real `lsteamclient.dll` (PE, debug-rich) is about
/// 34 MB.
pub const MAX_NTDLL_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_SO_BYTES: u64 = 4 * 1024 * 1024;
pub const MAX_DLL_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_LOADER_BYTES: u64 = 16 * 1024 * 1024;

/// The paths inside a CrossOver root (`runnerCrossover.ts`), `/`-joined.
pub const WIN_DLL_REL: &str = "lib/wine/x86_64-windows";
pub const UNIX_DLL_REL: &str = "lib/wine/x86_64-unix";
pub const NTDLL_REL: &str = "lib/wine/x86_64-windows/ntdll.dll";
pub const LOADER_REL: &str = "lib/wine/x86_64-unix/wine";
pub const WINELOADER_REL: &str = "bin/wineloader";
pub const DLL_REL: &str = "lib/wine/x86_64-windows/lsteamclient.dll";
pub const SO_REL: &str = "lib/wine/x86_64-unix/lsteamclient.so";

/// What every CrossOver bin directory ends in, before `/bin` (`CX_ROOT_SUFFIX`): the inner `CrossOver` of the app bundle.
pub const CX_ROOT_SUFFIX: &str = "/Contents/SharedSupport/CrossOver";

/// Which mode a clone is for. The DRM policy patches and fails closed; the overlay policy clones as it is and fails open
/// (D-07: the table of the difference is stated once, on this type, in 97.1-04's second task).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    /// The patched CrossOver clone of a SteamStub title's DRM mode.
    Drm,
    /// The re-signed clone that carries the Steam overlay (97.2 consumes it).
    Overlay,
}

impl Policy {
    /// `<appFolder>/steam-bridge/<mode>/runners`, the directory this policy's clones live in; `None` for an app folder that
    /// is empty, not absolute or holds a control character.
    pub fn runners_root(self, app_folder: &Path) -> Option<String> {
        match self {
            Policy::Drm => build_drm_paths(app_folder)
                .map(|paths| paths.runners_root.to_string_lossy().into_owned()),
            Policy::Overlay => {
                let folder = app_folder.to_string_lossy();
                if folder.is_empty()
                    || !folder.starts_with('/')
                    || folder.chars().any(|c| c < '\u{20}')
                {
                    return None;
                }
                Some(join_normalised(
                    &folder,
                    &["steam-bridge", "overlay", "runners"],
                ))
            }
        }
    }
}
