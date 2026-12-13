//! The per-launch verify of a cached runner clone, for both policies (`runnerVerify.ts` `verifyRunnerClone` and
//! `overlayRunnerClone.ts` `verifyOverlayRunnerClone`, Phase 97.1-04).
//!
//! A clone on disk is trusted only after it is re-hashed against its marker on every use (T-97.1-10): a mismatch refuses,
//! and the caller rebuilds the clone (or, when it is in use, asks the user to quit the game). The marker is the
//! TypeScript's own `gamelib-runner.json`, read by its field names and never rewritten here, so the clones the
//! TypeScript built on a user's disk verify as `source: cache` and nothing is rebuilt for nothing.
//!
//! - [`Policy::Drm`]: marker schema `2`, the installed CrossOver's build and ntdll hashes, the component id; then the
//!   `bin` link and the three `bin/` programs, the patched ntdll and its clean twin, `lsteamclient.dll` and `.so` against
//!   the marker and the component, the loader and `bin/wineloader` against the marker, the pinned mtime, and the dyld
//!   entitlement on the loader (and on `bin/wineloader` when the marker says it was re-signed).
//! - [`Policy::Overlay`]: marker schema `overlay-1`, the build, and for the signed wine loader and `bin/wineloader` the
//!   clone's hash against the marker, the installed file's hash against the one cloned, and the dyld entitlement.
//!
//! The marker is read as a JSON value, not a struct: the TypeScript compared members with `!==`, so a member that is
//! missing or of another type is a mismatch, and each refusal keeps the TypeScript's words. Where the TypeScript passed
//! through a Node error (a path in it, or a parser's own message), a failure to read is a fixed word here (T-28-04).
//! Never panics, never writes.

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde_json::Value;

use super::detect::CrossoverAllowed;
use super::fs::{basename, join, sha256_file, stat_regular, StatError};
use super::ports::RunToolPort;
use super::sign::{dump_loader_entitlements, DYLD_ENTITLEMENT, STOCK_LOADER_ENTITLEMENTS};
use super::{
    Policy, DLL_REL, DRM_MARKER_SCHEMA, LOADER_REL, MAX_DLL_BYTES, MAX_LOADER_BYTES,
    MAX_NTDLL_BYTES, MAX_SO_BYTES, NTDLL_REL, OVERLAY_MARKER_SCHEMA, RUNNER_TIMEOUTS, SO_REL,
    UNIX_DLL_REL, WINELOADER_REL, WIN_DLL_REL,
};

/// The runner's marker file name.
pub const RUNNER_MARKER_FILE: &str = "gamelib-runner.json";

/// Paths whose modification time (to the second) the clone must keep from the installed CrossOver: a missing `wine.inf`
/// mtime triggers a prefix update (56-01 contract).
pub const MTIME_PINNED_PATHS: [&str; 1] = ["share/wine/wine.inf"];

/// The largest overlay marker read (`MAX_MARKER_BYTES`).
const MAX_MARKER_BYTES: u64 = 64 * 1024;

/// What the `bin` link of a DRM clone must point at.
const BIN_LINK_TARGET: &str = "CrossOver-Hosted Application";

/// Why a regular read of a clone failed (the TypeScript passed Node's `ENOENT ... '<path>'` text through).
fn unreadable(name: &str) -> String {
    format!("cannot read {name}")
}

/// Where a ready runner came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerSource {
    /// A clone already on disk that verified.
    Cache,
    /// A clone built just now.
    Clone,
}

/// A runner clone the launch can use (`RunnerReady`): the paths inside it and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerReady {
    pub crossover_build: String,
    /// `<runners>/crossover-<build>`.
    pub runner_dir: String,
    /// `<runner_dir>/CrossOver`.
    pub cx_root: String,
    pub wrapper_bin: String,
    pub wineloader_bin: String,
    pub wineserver_bin: String,
    pub windows_dll_dir: String,
    pub unix_dll_dir: String,
    pub source: RunnerSource,
    /// Whether `bin/wineloader` carries the dyld entitlement (D-05, best effort). DRM only.
    pub wineloader_resigned: Option<bool>,
    pub provenance_remaining: Option<bool>,
    pub clone_method: Option<String>,
    pub pruned: Vec<String>,
    pub prune_skipped: Vec<String>,
}

/// `readyFor`: the ready shape of the clone at `runner_dir`, from `source`, with nothing pruned.
pub fn ready_for(runner_dir: &str, build: &str, source: RunnerSource) -> RunnerReady {
    let cx_root = join(runner_dir, "CrossOver");
    RunnerReady {
        crossover_build: build.to_string(),
        runner_dir: runner_dir.to_string(),
        wrapper_bin: join(&join(&cx_root, "bin"), "wine"),
        wineloader_bin: join(&join(&cx_root, "bin"), "wineloader"),
        wineserver_bin: join(&join(&cx_root, "bin"), "wineserver"),
        windows_dll_dir: join(&cx_root, WIN_DLL_REL),
        unix_dll_dir: join(&cx_root, UNIX_DLL_REL),
        cx_root,
        source,
        wineloader_resigned: None,
        provenance_remaining: None,
        clone_method: None,
        pruned: Vec::new(),
        prune_skipped: Vec::new(),
    }
}

/// What a DRM verify expects of the clone (`RunnerVerifyExpect`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrmExpect {
    pub crossover_build: String,
    pub clean_ntdll_sha256: String,
    /// The patched ntdll's sha256: the pinned row's.
    pub patched_ntdll_sha256: String,
    /// The installed CrossOver's root, for the mtime check.
    pub cx_root: String,
    pub component_id: String,
    /// The component's `lsteamclient.dll` and `.so`, hashed against the clone's.
    pub lsteamclient_dll: String,
    pub lsteamclient_so: String,
}

impl DrmExpect {
    /// What detection ([`CrossoverAllowed`], DRM policy) and the component say a clone must be; `None` for a detection
    /// that read no ntdll (the overlay policy's).
    pub fn from_detected(
        crossover: &CrossoverAllowed,
        component_id: &str,
        lsteamclient_dll: &str,
        lsteamclient_so: &str,
    ) -> Option<DrmExpect> {
        let ntdll = crossover.ntdll.as_ref()?;
        Some(DrmExpect {
            crossover_build: crossover.crossover_build.clone(),
            clean_ntdll_sha256: ntdll.clean_sha256.clone(),
            patched_ntdll_sha256: ntdll.row.patched_sha256.to_string(),
            cx_root: crossover.cx_root.clone(),
            component_id: component_id.to_string(),
            lsteamclient_dll: lsteamclient_dll.to_string(),
            lsteamclient_so: lsteamclient_so.to_string(),
        })
    }
}

/// What an overlay verify expects of the clone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayExpect {
    pub crossover_build: String,
    /// The installed CrossOver's root: its loaders are re-hashed against the ones the clone was signed from.
    pub cx_root: String,
}

/// What a verify expects, by policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyExpect {
    Drm(DrmExpect),
    Overlay(OverlayExpect),
}

impl VerifyExpect {
    pub fn policy(&self) -> Policy {
        match self {
            VerifyExpect::Drm(_) => Policy::Drm,
            VerifyExpect::Overlay(_) => Policy::Overlay,
        }
    }
}

/// A clone that did not verify, with the TypeScript's own reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyRefusal(pub String);

fn bad<T>(reason: impl Into<String>) -> Result<T, VerifyRefusal> {
    Err(VerifyRefusal(reason.into()))
}

fn stat_failed(e: &StatError) -> VerifyRefusal {
    VerifyRefusal(e.message())
}

/// A member of the marker compared as the TypeScript's `!==` did: only a string equal to `want` matches.
fn member_is(marker: &Value, key: &str, want: &str) -> bool {
    marker.get(key).and_then(Value::as_str) == Some(want)
}

/// The seconds of a file's modification time, followed through links (`Math.floor(mtimeMs / 1000)`).
fn mtime_secs(path: &str) -> Result<u64, VerifyRefusal> {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .ok_or_else(|| VerifyRefusal(unreadable(basename(path))))
}

/// `sha256File` of a path already checked as a regular file: a read failure is the fixed word.
fn hash(path: &str) -> Result<String, VerifyRefusal> {
    sha256_file(Path::new(path)).map_err(|_| VerifyRefusal(unreadable(basename(path))))
}

/// `statRegular` then `sha256File`.
fn hash_regular(path: &str, max: u64) -> Result<String, VerifyRefusal> {
    stat_regular(Path::new(path), max).map_err(|e| stat_failed(&e))?;
    hash(path)
}

/// Whether the loader at `path` holds every key a re-signed loader must: the five stock ones and dyld.
async fn holds_all_six(
    tools: &dyn RunToolPort,
    path: &str,
    what: &str,
) -> Result<(), VerifyRefusal> {
    let Some(keys) = dump_loader_entitlements(tools, path, RUNNER_TIMEOUTS.codesign).await else {
        return bad(format!("{what} entitlements unreadable"));
    };
    for key in STOCK_LOADER_ENTITLEMENTS
        .iter()
        .copied()
        .chain(std::iter::once(DYLD_ENTITLEMENT))
    {
        if !keys.iter().any(|k| k == key) {
            return bad(format!("{what} lacks entitlement {key}"));
        }
    }
    Ok(())
}

/// The cheap per-launch verify (RESEARCH F8, D-10): `Ok` is the ready shape of the clone as a cache hit, `Err` the reason
/// it must not be used. Never writes; the only child it runs is `codesign -d`.
///
/// A plain `fn` that returns the future, not an `async fn`: the plan's acceptance names `pub fn verify_runner`, and the
/// returned future is `Send` and borrows its three arguments for exactly `'a`.
#[allow(clippy::manual_async_fn)]
pub fn verify_runner<'a>(
    tools: &'a dyn RunToolPort,
    runner_dir: &'a str,
    expect: &'a VerifyExpect,
) -> impl std::future::Future<Output = Result<RunnerReady, VerifyRefusal>> + Send + 'a {
    async move {
        match expect {
            VerifyExpect::Drm(drm) => verify_drm(tools, runner_dir, drm).await,
            VerifyExpect::Overlay(overlay) => verify_overlay(tools, runner_dir, overlay).await,
        }
    }
}

async fn verify_drm(
    tools: &dyn RunToolPort,
    runner_dir: &str,
    e: &DrmExpect,
) -> Result<RunnerReady, VerifyRefusal> {
    let cx = join(runner_dir, "CrossOver");
    for dir in [runner_dir, cx.as_str()] {
        let meta =
            fs::symlink_metadata(dir).map_err(|_| VerifyRefusal(unreadable(basename(dir))))?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return bad(format!("{} is not a real directory", basename(dir)));
        }
    }

    let marker: Value = fs::read(join(runner_dir, RUNNER_MARKER_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_str(&String::from_utf8_lossy(&bytes)).ok())
        .ok_or_else(|| VerifyRefusal("marker unreadable".to_string()))?;
    if marker.get("schema").and_then(Value::as_f64) != Some(DRM_MARKER_SCHEMA as f64) {
        return bad("marker schema mismatch");
    }
    if !(member_is(&marker, "crossoverBuild", &e.crossover_build)
        && member_is(&marker, "cleanNtdllSha256", &e.clean_ntdll_sha256)
        && member_is(&marker, "patchedNtdllSha256", &e.patched_ntdll_sha256))
    {
        return bad("marker does not match the installed CrossOver");
    }
    if !member_is(&marker, "componentId", &e.component_id) {
        return bad("marker component id differs");
    }

    let bin = join(&cx, "bin");
    let link = fs::symlink_metadata(&bin).map_err(|_| VerifyRefusal(unreadable("bin")))?;
    let points_right = link.file_type().is_symlink()
        && fs::read_link(&bin)
            .ok()
            .is_some_and(|target| target.to_string_lossy() == BIN_LINK_TARGET);
    if !points_right {
        return bad("bin symlink missing or changed");
    }
    for name in ["wine", "wineloader", "wineserver"] {
        let meta = fs::metadata(join(&bin, name)).map_err(|_| VerifyRefusal(unreadable(name)))?;
        if !meta.is_file() || !is_executable(&meta) {
            return bad(format!("bin/{name} is not executable"));
        }
    }

    let ntdll = join(&cx, NTDLL_REL);
    if hash_regular(&ntdll, MAX_NTDLL_BYTES)? != e.patched_ntdll_sha256 {
        return bad("ntdll.dll does not match the patched hash");
    }
    let orig = format!("{ntdll}.gamelib-orig");
    if hash_regular(&orig, MAX_NTDLL_BYTES)? != e.clean_ntdll_sha256 {
        return bad("ntdll.dll.gamelib-orig does not match the clean hash");
    }

    let builtins: [(&str, &str, &str, u64, &str); 2] = [
        (
            "lsteamclient.dll",
            DLL_REL,
            &e.lsteamclient_dll,
            MAX_DLL_BYTES,
            "lsteamclientDllSha256",
        ),
        (
            "lsteamclient.so",
            SO_REL,
            &e.lsteamclient_so,
            MAX_SO_BYTES,
            "lsteamclientSoSha256",
        ),
    ];
    for (name, rel, source, max, member) in builtins {
        let path = join(&cx, rel);
        if stat_regular(Path::new(&path), max).is_err() {
            return bad(format!("{name} missing or not a regular file"));
        }
        let have = hash(&path)?;
        if !member_is(&marker, member, &have) {
            return bad(format!("{name} differs from marker"));
        }
        let Ok(from_component) = sha256_file(Path::new(source)) else {
            return bad(format!("{name} component file unreadable"));
        };
        if have != from_component {
            return bad(format!("{name} differs from the component"));
        }
    }

    let loader = join(&cx, LOADER_REL);
    if !member_is(
        &marker,
        "loaderSha256",
        &hash_regular(&loader, MAX_LOADER_BYTES)?,
    ) {
        return bad("loader differs from marker");
    }
    let wineloader = join(&cx, WINELOADER_REL);
    if !member_is(
        &marker,
        "wineloaderSha256",
        &hash_regular(&wineloader, MAX_LOADER_BYTES)?,
    ) {
        return bad("wineloader differs from marker");
    }

    for rel in MTIME_PINNED_PATHS {
        if mtime_secs(&join(&cx, rel))? != mtime_secs(&join(&e.cx_root, rel))? {
            return bad(format!("mtime of {rel} differs from the installed copy"));
        }
    }

    holds_all_six(tools, &loader, "loader").await?;
    let resigned = marker.get("wineloaderResigned").and_then(Value::as_bool) == Some(true);
    if resigned {
        holds_all_six(tools, &wineloader, "wineloader").await?;
    }

    let mut ready = ready_for(runner_dir, &e.crossover_build, RunnerSource::Cache);
    ready.wineloader_resigned = Some(resigned);
    Ok(ready)
}

#[cfg(unix)]
fn is_executable(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_meta: &fs::Metadata) -> bool {
    true
}

async fn verify_overlay(
    tools: &dyn RunToolPort,
    runner_dir: &str,
    e: &OverlayExpect,
) -> Result<RunnerReady, VerifyRefusal> {
    let marker_path = join(runner_dir, RUNNER_MARKER_FILE);
    stat_regular(Path::new(&marker_path), MAX_MARKER_BYTES).map_err(|err| stat_failed(&err))?;
    let marker: Value = fs::read(&marker_path)
        .ok()
        .and_then(|bytes| serde_json::from_str(&String::from_utf8_lossy(&bytes)).ok())
        .ok_or_else(|| VerifyRefusal("marker unreadable".to_string()))?;
    if !member_is(&marker, "schema", OVERLAY_MARKER_SCHEMA) {
        return bad("marker schema changed");
    }
    if !member_is(&marker, "crossoverBuild", &e.crossover_build) {
        return bad("marker build differs");
    }
    let clone_root = join(runner_dir, "CrossOver");
    let pairs: [(&str, &str, &str, &str); 2] = [
        (
            LOADER_REL,
            "wineLoaderSha256",
            "sourceWineLoaderSha256",
            "wine loader",
        ),
        (
            WINELOADER_REL,
            "wineloaderSha256",
            "sourceWineloaderSha256",
            "wineloader",
        ),
    ];
    for (rel, clone_member, source_member, label) in pairs {
        let clone = join(&clone_root, rel);
        if !member_is(
            &marker,
            clone_member,
            &hash_regular(&clone, MAX_LOADER_BYTES)?,
        ) {
            return bad(format!("{label} changed since it was signed"));
        }
        let source = join(&e.cx_root, rel);
        if !member_is(
            &marker,
            source_member,
            &hash_regular(&source, MAX_LOADER_BYTES)?,
        ) {
            return bad(format!("installed {label} differs from the one cloned"));
        }
        let holds_dyld = dump_loader_entitlements(tools, &clone, RUNNER_TIMEOUTS.codesign)
            .await
            .is_some_and(|keys| keys.iter().any(|k| k == DYLD_ENTITLEMENT));
        if !holds_dyld {
            return bad(format!("{label} lacks the dyld entitlement"));
        }
    }
    Ok(ready_for(
        runner_dir,
        &e.crossover_build,
        RunnerSource::Cache,
    ))
}
