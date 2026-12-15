//! The bridge's one clone core (Phase 97.1, D-07).
//!
//! The bridge runs a game under a clone of the installed CrossOver, and the DRM mode and the overlay each used to
//! carry their own copy of that clone's machinery in TypeScript. D-07 makes it one core in this module, with the two
//! modes as policies over it: the DRM policy patches the clone's `ntdll.dll` (97.1-01) and launches the game under
//! it; the overlay policy (97.2) injects the overlay shim. The core is filled plan by plan in 97.1, held at every step
//! to goldens recorded from the TypeScript (record before port, 95 D-03).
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
//! - [`verify`] (97.1-04): the per-launch verify of a cached clone, for both markers.
//! - [`sign`] (97.1-04): the entitlement dump, the loader signer and the xattr scrub.
//! - [`runner_settings`] (97.1-04): the DRM runner's bottle settings.
//! - [`build`] (97.1-05): [`build::ensure_runner`], the one build of a runner for either policy, with the `cp` fallback, its
//!   failure arms, the stale-runner prune and a clean stop at quit.
//! - [`flights`] (97.1-05): the single-flight map and the boot's signer.
//!
//! # The policy table (D-07: the difference, stated once)
//!
//! Every clone function takes a [`Policy`]; no second clone implementation exists. The two modes differ in exactly these
//! rows, and every row is one method of [`Policy`]:
//!
//! | Row | [`Policy::Drm`] | [`Policy::Overlay`] |
//! |---|---|---|
//! | Allowed builds ([`Policy::allowed_build`]) | a build in the ntdll patch table whose clean `ntdll.dll` hashes to its row (D-08, else `unsupported-crossover`) | any build shaped like a CrossOver version (D-06) |
//! | Patch ([`Policy::patches_ntdll`]) | the clone's `ntdll.dll` is patched, the clean one kept as `ntdll.dll.gamelib-orig` | none |
//! | Builtins ([`Policy::installs_builtins`]) | `lsteamclient.dll` and `.so` from the component (the `.so` unsigned) | none |
//! | Loader signing ([`Policy::loader_sign_mode`]) | [`SignMode::Strict`]: the five stock keys, or those and dyld, and exactly the six signed | [`SignMode::Derived`]: every dumped key and dyld |
//! | `bin/wineloader` ([`Policy::wineloader_required`]) | best effort (`wineloaderResigned`) | required |
//! | Root ([`Policy::runners_root`]) | `<app>/steam-bridge/drm/runners` | `<app>/steam-bridge/overlay/runners` |
//! | Marker ([`Policy::marker_schema`]) | schema `2`: the clean and patched ntdll, the component, the builtins, both loaders | schema `"overlay-1"`: both loaders, signed and as installed |
//! | Failure ([`Policy::fails_closed`]) | fail closed (a [`DrmStep`](crate::head::notices::DrmStep), the launch stops) | fail open (an overlay step error, the launch goes on) |
//!
//! Everything else is shared: the five tools and their timeouts, the targeted xattr scrub, the clone by `cp -c -R` then
//! `cp -R -p`, the prune that skips a clone in use, the re-hash on every use and the entitlement parse.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

pub mod build;
pub mod detect;
pub mod flights;
pub mod fs;
pub mod ntdll_patch;
pub mod patch_table;
pub mod ports;
pub mod runner_settings;
pub mod sign;
pub mod verify;

use crate::drm::paths::{build_drm_paths, join_normalised};
use detect::CrossoverAllowed;
use flights::RunnerFlights;
use ntdll_patch::{apply_ntdll_patch, NtdllPatchResult};
use patch_table::{find_ntdll_patch_row, NtdllPatchRow};
use ports::RunToolPort;

/// `CROSSOVER_BUILD_RE.test(text)`: whether `text` is shaped like a CrossOver `CFBundleVersion` (`26.3.0.39832`).
pub fn is_crossover_build(text: &str) -> bool {
    crate::drm::mode::is_crossover_build(text)
}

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
/// (D-07: the table of the difference is in this module's documentation, one method per row).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    /// The patched CrossOver clone of a SteamStub title's DRM mode.
    Drm,
    /// The re-signed clone that carries the Steam overlay (97.2 consumes it).
    Overlay,
}

/// How a loader's entitlements are decided when it is re-signed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignMode {
    /// Exactly the five stock keys, or those five and dyld, are accepted, and exactly the six are signed.
    Strict,
    /// Every key the loader holds, and dyld.
    Derived,
}

/// What a policy's marker says its schema is: a number (the DRM marker's `2`) or a word (the overlay marker's
/// `"overlay-1"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerSchema {
    Number(u64),
    Text(&'static str),
}

/// The DRM marker's schema (D-05: schema 2 added `wineloaderSha256` and `wineloaderResigned`).
pub const DRM_MARKER_SCHEMA: u64 = 2;

/// The overlay marker's schema.
pub const OVERLAY_MARKER_SCHEMA: &str = "overlay-1";

impl Policy {
    /// Whether `build` may be cloned. The DRM policy needs the build's pinned row and a `clean_ntdll_sha256` that is that
    /// row's (D-08); the overlay policy needs only a build that looks like one.
    pub fn allowed_build(self, build: &str, clean_ntdll_sha256: Option<&str>) -> bool {
        match self {
            Policy::Drm => {
                clean_ntdll_sha256.is_some_and(|sha| find_ntdll_patch_row(build, sha).is_some())
            }
            Policy::Overlay => is_crossover_build(build),
        }
    }

    /// Whether the clone's `ntdll.dll` is patched (and so read, hashed and kept clean beside it).
    pub fn patches_ntdll(self) -> bool {
        self == Policy::Drm
    }

    /// Whether `lsteamclient.dll` and `.so` are installed into the clone from the component.
    pub fn installs_builtins(self) -> bool {
        self == Policy::Drm
    }

    /// How the loader (`lib/wine/x86_64-unix/wine`) is signed.
    pub fn loader_sign_mode(self) -> SignMode {
        match self {
            Policy::Drm => SignMode::Strict,
            Policy::Overlay => SignMode::Derived,
        }
    }

    /// Whether `bin/wineloader` must be re-signed: the overlay's must, the DRM's is best effort.
    pub fn wineloader_required(self) -> bool {
        self == Policy::Overlay
    }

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

    /// The schema this policy's marker carries.
    pub fn marker_schema(self) -> MarkerSchema {
        match self {
            Policy::Drm => MarkerSchema::Number(DRM_MARKER_SCHEMA),
            Policy::Overlay => MarkerSchema::Text(OVERLAY_MARKER_SCHEMA),
        }
    }

    /// Whether a failure stops the launch (DRM) or only costs the feature (the overlay).
    pub fn fails_closed(self) -> bool {
        self == Policy::Drm
    }

    /// The step word of a refused detection: `unsupported-crossover` (a DRM step) or `crossover-detect` (an overlay one).
    pub fn detect_step(self) -> &'static str {
        match self {
            Policy::Drm => "unsupported-crossover",
            Policy::Overlay => "crossover-detect",
        }
    }
}

/// The ntdll patch a DRM build applies: `apply_ntdll_patch`'s shape, so a test can stand in for it over a synthetic image
/// (`RunnerCloneDeps.applyPatch` of the TypeScript).
pub type ApplyPatch<'a> = &'a (dyn Fn(&[u8], &[u8], &NtdllPatchRow<'_>) -> NtdllPatchResult + Sync);

/// A fresh name for a partial directory (`mkdtemp`'s six random characters).
pub type PartialSuffix<'a> = &'a (dyn Fn() -> String + Sync);

/// Milliseconds since the epoch, for the marker's `createdAt`.
pub type ClockMs<'a> = &'a (dyn Fn() -> u64 + Sync);

/// What [`build::ensure_runner`] runs over: the tool port, the boot's flights, the quit token and the few seams the
/// TypeScript took as `deps`.
///
/// The seams default to production behaviour ([`CloneCtx::new`]): the real ntdll patch, a random partial name, no
/// progress callback. A test overrides the public fields.
pub struct CloneCtx<'a> {
    /// The five tools, through one port (T-97.1-12).
    pub tools: &'a dyn RunToolPort,
    /// The single-flight map and the signer, one per boot.
    pub flights: &'a RunnerFlights,
    /// Cancelled when GameLib quits: a running clone is cancelled through its cancel id and answers `Cancelled`.
    pub token: &'a CancellationToken,
    /// The marker's `createdAt` clock.
    pub clock: ClockMs<'a>,
    /// The DRM policy's patch step (`apply_ntdll_patch` unless a test stands in).
    pub apply_patch: ApplyPatch<'a>,
    /// The name of a new partial directory after `.crossover-<build>.partial-`.
    pub partial_suffix: PartialSuffix<'a>,
    /// Called once, when the clone's `cp` is about to start (`onCloneStart`: the progress context of a slow step).
    pub on_clone_start: Option<&'a (dyn Fn() + Sync)>,
}

impl<'a> CloneCtx<'a> {
    pub fn new(
        tools: &'a dyn RunToolPort,
        flights: &'a RunnerFlights,
        token: &'a CancellationToken,
        clock: ClockMs<'a>,
    ) -> CloneCtx<'a> {
        CloneCtx {
            tools,
            flights,
            token,
            clock,
            apply_patch: &apply_ntdll_patch,
            partial_suffix: &build::random_partial_suffix,
            on_clone_start: None,
        }
    }
}

/// What one build of a runner is asked of: the installed CrossOver as the policy allowed it, where the DRM policy's
/// component files are, and the runners root the clone lands in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerInput {
    /// The installed CrossOver ([`Policy::allowed_build`] already said yes). The DRM policy needs its `ntdll` facts.
    pub crossover: CrossoverAllowed,
    /// `<components>/steamclient-layer-cx<build>`: holds `lsteamclient.dll`, `lsteamclient.so` and
    /// `detour-cx<build>.bin`, and names the component by its own name. Required by the DRM policy, ignored by the overlay.
    pub component_dir: Option<PathBuf>,
    /// The policy's runners root (`<app>/steam-bridge/{drm,overlay}/runners`, [`Policy::runners_root`]).
    pub runners_root: PathBuf,
}

/// The DRM runner's `gamelib-runner.json` (schema 2). Field names are the TypeScript's, in its order, so a marker either
/// side wrote reads on the other: the Rust verifier reuses every clone the TypeScript built.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrmMarker {
    pub schema: u64,
    pub crossover_build: String,
    pub clean_ntdll_sha256: String,
    pub patched_ntdll_sha256: String,
    pub component_id: String,
    pub lsteamclient_dll_sha256: String,
    pub lsteamclient_so_sha256: String,
    pub loader_sha256: String,
    pub wineloader_sha256: String,
    pub wineloader_resigned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clone_method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
}

/// The overlay runner's `gamelib-runner.json` (schema `overlay-1`): the loaders' hashes as signed and as installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayMarker {
    pub schema: String,
    pub crossover_build: String,
    pub wine_loader_sha256: String,
    pub wineloader_sha256: String,
    pub source_wine_loader_sha256: String,
    pub source_wineloader_sha256: String,
    pub clone_method: String,
    pub created_at: String,
}

/// A runner's marker, whichever policy wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloneMarker {
    Drm(DrmMarker),
    Overlay(OverlayMarker),
}

impl CloneMarker {
    /// Reads `text` as `policy`'s marker; `None` when it is not JSON of that marker's shape or its schema is not the
    /// policy's.
    pub fn parse(policy: Policy, text: &str) -> Option<CloneMarker> {
        match policy {
            Policy::Drm => serde_json::from_str::<DrmMarker>(text)
                .ok()
                .filter(|m| m.schema == DRM_MARKER_SCHEMA)
                .map(CloneMarker::Drm),
            Policy::Overlay => serde_json::from_str::<OverlayMarker>(text)
                .ok()
                .filter(|m| m.schema == OVERLAY_MARKER_SCHEMA)
                .map(CloneMarker::Overlay),
        }
    }

    /// The marker as the TypeScript writes it: two-space-indented JSON.
    pub fn to_text(&self) -> String {
        match self {
            CloneMarker::Drm(m) => serde_json::to_string_pretty(m),
            CloneMarker::Overlay(m) => serde_json::to_string_pretty(m),
        }
        .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use patch_table::NTDLL_PATCH_ROWS;

    const REAL_DRM_MARKER: &str = r#"{
  "schema": 2,
  "crossoverBuild": "26.3.0.39832",
  "cleanNtdllSha256": "6dff64c00793ce92124f1316985c63783f539f26b392975c70f57637458d2387",
  "patchedNtdllSha256": "c0e21a9a5250f0a97c08d3c3e1798566255387213e2553b1e555264fb9ded97e",
  "componentId": "steamclient-layer-cx26.3.0.39832",
  "lsteamclientDllSha256": "aa",
  "lsteamclientSoSha256": "bb",
  "loaderSha256": "cc",
  "wineloaderSha256": "dd",
  "wineloaderResigned": true,
  "cloneMethod": "cp -c",
  "createdAt": "2026-11-29T12:00:00.000Z"
}"#;

    const REAL_OVERLAY_MARKER: &str = r#"{
  "schema": "overlay-1",
  "crossoverBuild": "26.3.0.39832",
  "wineLoaderSha256": "aa",
  "wineloaderSha256": "bb",
  "sourceWineLoaderSha256": "cc",
  "sourceWineloaderSha256": "dd",
  "cloneMethod": "cp -c",
  "createdAt": "2026-11-29T12:00:00.000Z"
}"#;

    #[test]
    fn the_policy_table_is_what_the_module_doc_says() {
        assert!(Policy::Drm.patches_ntdll() && !Policy::Overlay.patches_ntdll());
        assert!(Policy::Drm.installs_builtins() && !Policy::Overlay.installs_builtins());
        assert_eq!(Policy::Drm.loader_sign_mode(), SignMode::Strict);
        assert_eq!(Policy::Overlay.loader_sign_mode(), SignMode::Derived);
        assert!(!Policy::Drm.wineloader_required() && Policy::Overlay.wineloader_required());
        assert!(Policy::Drm.fails_closed() && !Policy::Overlay.fails_closed());
        assert_eq!(
            Policy::Drm.marker_schema(),
            MarkerSchema::Number(DRM_MARKER_SCHEMA)
        );
        assert_eq!(
            Policy::Overlay.marker_schema(),
            MarkerSchema::Text("overlay-1")
        );
        assert_eq!(Policy::Drm.detect_step(), "unsupported-crossover");
        assert_eq!(Policy::Overlay.detect_step(), "crossover-detect");
    }

    #[test]
    fn the_allowed_builds_are_the_table_for_drm_and_any_build_for_the_overlay() {
        let row = &NTDLL_PATCH_ROWS[0];
        assert!(Policy::Drm.allowed_build(row.crossover_build, Some(row.clean_sha256)));
        assert!(!Policy::Drm.allowed_build(row.crossover_build, Some(&"0".repeat(64))));
        assert!(!Policy::Drm.allowed_build(row.crossover_build, None));
        assert!(!Policy::Drm.allowed_build("27.0.0.1", Some(row.clean_sha256)));
        assert!(Policy::Overlay.allowed_build("27.0.0.1", None));
        assert!(!Policy::Overlay.allowed_build("banana", None));
    }

    #[test]
    fn the_runners_roots_are_apart_and_need_a_plain_absolute_app_folder() {
        let app = Path::new("/h/Library/Application Support/GameLib");
        assert_eq!(
            Policy::Drm.runners_root(app).as_deref(),
            Some("/h/Library/Application Support/GameLib/steam-bridge/drm/runners")
        );
        assert_eq!(
            Policy::Overlay.runners_root(app).as_deref(),
            Some("/h/Library/Application Support/GameLib/steam-bridge/overlay/runners")
        );
        for bad in ["", "relative/path", "/with\nnewline"] {
            assert_eq!(Policy::Drm.runners_root(Path::new(bad)), None, "{bad:?}");
            assert_eq!(
                Policy::Overlay.runners_root(Path::new(bad)),
                None,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn the_markers_read_and_write_the_typescripts_field_names() {
        let drm = CloneMarker::parse(Policy::Drm, REAL_DRM_MARKER).expect("a DRM marker");
        assert_eq!(drm.to_text(), REAL_DRM_MARKER);
        let overlay =
            CloneMarker::parse(Policy::Overlay, REAL_OVERLAY_MARKER).expect("an overlay marker");
        assert_eq!(overlay.to_text(), REAL_OVERLAY_MARKER);
        // Each policy reads only its own schema.
        assert_eq!(CloneMarker::parse(Policy::Drm, REAL_OVERLAY_MARKER), None);
        assert_eq!(CloneMarker::parse(Policy::Overlay, REAL_DRM_MARKER), None);
        let old_schema = REAL_DRM_MARKER.replace("\"schema\": 2", "\"schema\": 1");
        assert_eq!(CloneMarker::parse(Policy::Drm, &old_schema), None);
    }
}
