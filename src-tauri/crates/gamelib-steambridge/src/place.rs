//! Shim placement (95-10), ported from `placeShimForGame` (`shimGenerate.ts`), `placeShimForGameInner` and the
//! withhold rules (`shimPlacement.ts`). Replayed against the `place` goldens (`tests/golden_place.rs`).
//!
//! `place_shim` puts GameLib's own `steam_api(64).dll` next to a bridge game's exe, inside the title's bridge
//! bottle, after proving the shim covers what the game imports. In the order the TypeScript runs it:
//!
//! 1. the guards, before any file is read: a numeric app id (T-24-06), a bottle name that sanitises (the
//!    default is this title's own per-game bridge bottle), and an exe that resolves inside that bottle by
//!    resolve-and-relative (T-95-28);
//! 2. the import scan of the exe, which says the arch and so the file name, or that the exe imports nothing;
//! 3. an exe that imports nothing walks the install tree (CR-04): a `steam_api(64).dll` found there is
//!    runtime-loaded and is placed over, an Unreal title's Steamworks folder included; none found is
//!    `no-steam-api`;
//! 4. an exe that imports `steam_api` gets the identity guard (a byte-identical shim is `already-placed`),
//!    the importer PEs of the install tree merged in, the interface versions read from the original before
//!    it is overwritten, the coverage verdict, and the withhold rules;
//! 5. the copy, after a `.gamelib-orig` backup of a game's own dll. Only `steam_api.dll` and
//!    `steam_api64.dll` are ever written, a backup carrying shim bytes is never restored from, and a path
//!    outside the bottle is never touched (T-95-27);
//! 6. the DRM stamp ([`crate::drm_stamp`]), which only reports.
//!
//! The built shim paths are the shell's [`BridgePaths`](crate::ports::BridgePaths), never an argument
//! (T-95-28). Nothing here spawns a process or calls TypeScript (D-03).
//!
//! Secret hygiene (T-28-04): nothing logs a path, an app id or a symbol name.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, OnceLock};

use gamelib_scan::interface_versions::DEFAULT_MAX_BYTES;
use gamelib_steaminstall::bridge_facts::{
    bottle_dir, bridge_bottle_name_for, find_bridge_install_bottle, sanitize_bottle_name,
};
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::coverage::{
    classify_unservable_interface_versions, evaluate_shim_coverage, extract_steam_api_names,
    find_runner_unserved_exports, resolve_required_interface_versions,
    select_interface_version_pool, shim_export_set_version, uncovered,
    uses_runtime_interface_lookup, CoverageInput,
};
use crate::drm_stamp::{stamp_for, DrmSignal, Stamp, Wrapper};
use crate::originals::{
    backup_fingerprint_changed, backup_original_before_overwrite, backup_path_for,
    collect_original_fingerprints, is_byte_identical, is_gamelib_shim_file,
    parent_is_within_bottle, probe_original_backup, read_versions_or_empty,
    restore_original_if_backed_up, write_file_atomically, BackupRefusal, OriginalProbe,
    RestoreOutcome, BRIDGE_SHIM64_FILENAME, BRIDGE_SHIM_FILENAME, ORIGINAL_BACKUP_SUFFIX,
};
use crate::ports::BridgeCtx;
use crate::verdict::{Fingerprint, ScanArch, ScanStatus};
use crate::walk::{
    find_runtime_loaded_steam_api_dlls, find_steam_api_importer_pes, find_unreal_layout,
    is_contained_within, lexical_resolve, partition_managed_imports, read_file_effective_arch,
    resolve_walk_root, scan_managed_steam_api, served_families_for, ManagedScanResult,
    RuntimeSteamApiDll, SteamApiImporterPe, UnrealLayout, WalkWarning, IL2CPP_REASON,
};

/// The longest app id, bottle name and path the op takes, in UTF-16 code units (zod's `.length`).
pub const APP_ID_MAX: usize = 64;
pub const BOTTLE_NAME_MAX: usize = 256;
pub const PATH_MAX: usize = 4096;
/// The most persisted interface versions and fingerprints an op takes, and the longest key or value.
pub const PERSISTED_MAX_ENTRIES: usize = 256;
pub const PERSISTED_TEXT_MAX: usize = 1024;

/// One persisted original fingerprint: size and lowercase hex sha1, as the verdict recorded them.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PersistedFingerprint {
    pub size: u64,
    pub sha1: String,
}

/// `steambridge_place_shim`'s one argument object. The built shim paths are not here: they come from the
/// shell's `BridgePaths` (T-95-28).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlaceArgs {
    pub app_id: String,
    pub game_exe_path: String,
    /// The bridge bottle to place into; absent means this title's own bridge bottle.
    #[serde(default)]
    pub bottle_name: Option<String>,
    /// The caller's persisted interface versions, used only when the file at the target is an older GameLib
    /// shim with no restorable backup.
    #[serde(default)]
    pub persisted_interface_versions: Option<BTreeMap<String, String>>,
    /// The fingerprints the persisted verdict recorded per shim path (quick 261026-lif).
    #[serde(default)]
    pub persisted_original_fingerprints: Option<BTreeMap<String, PersistedFingerprint>>,
    /// CR-04: the root of the game's install tree, walked when the exe imports nothing.
    #[serde(default)]
    pub game_install_root: Option<String>,
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

impl PlaceArgs {
    /// Every string and list within its bound (UTF-16 code units, as zod counts). The shell's generated
    /// decode and this one see the same limits.
    pub fn within_bounds(&self) -> bool {
        let text_ok = |s: &str, max: usize| utf16_len(s) <= max;
        let persisted_ok = |s: &str| text_ok(s, PERSISTED_TEXT_MAX);
        text_ok(&self.app_id, APP_ID_MAX)
            && text_ok(&self.game_exe_path, PATH_MAX)
            && self
                .bottle_name
                .as_deref()
                .is_none_or(|s| text_ok(s, BOTTLE_NAME_MAX))
            && self
                .game_install_root
                .as_deref()
                .is_none_or(|s| text_ok(s, PATH_MAX))
            && self.persisted_interface_versions.as_ref().is_none_or(|m| {
                m.len() <= PERSISTED_MAX_ENTRIES
                    && m.iter().all(|(k, v)| persisted_ok(k) && persisted_ok(v))
            })
            && self
                .persisted_original_fingerprints
                .as_ref()
                .is_none_or(|m| {
                    m.len() <= PERSISTED_MAX_ENTRIES
                        && m.iter()
                            .all(|(k, v)| persisted_ok(k) && text_ok(&v.sha1, 64))
                })
    }
}

/// The result's status, as the TypeScript `PlaceShimResult` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceStatus {
    Placed,
    AlreadyPlaced,
    PlacedMiss,
    NoSteamApi,
    Withheld,
    ShimNotBuilt,
    Error,
}

impl PlaceStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            PlaceStatus::Placed => "placed",
            PlaceStatus::AlreadyPlaced => "already-placed",
            PlaceStatus::PlacedMiss => "placed-miss",
            PlaceStatus::NoSteamApi => "no-steam-api",
            PlaceStatus::Withheld => "withheld",
            PlaceStatus::ShimNotBuilt => "shim-not-built",
            PlaceStatus::Error => "error",
        }
    }
}

/// `SteamBridgeScanVerdict['managedScan']`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlacedManagedScan {
    Mono {
        assemblies: usize,
        unserved_family_imports: usize,
    },
    Il2cpp,
}

/// The scan verdict a placement hands its caller to persist.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceVerdict {
    pub status: ScanStatus,
    pub arch: ScanArch,
    pub missing_symbols: Vec<String>,
    pub interface_versions: Vec<(String, String)>,
    pub stubbed_interfaces: Vec<String>,
    pub scanned_at: String,
    pub managed_scan: Option<PlacedManagedScan>,
    pub original_fingerprints: Option<BTreeMap<String, Fingerprint>>,
    /// The missing symbols a PE of the game imports, set only when the shim was placed despite them (quick 261230-r7h).
    /// Managed (Mono) names stay out: P/Invoke binds lazily, so an unserved one may never be called.
    pub missing_imports: Vec<String>,
    /// `drmWrapper: 'steamstub'`, stamped after the placement.
    pub steamstub: bool,
}

fn arch_word(arch: ScanArch) -> &'static str {
    match arch {
        ScanArch::X86 => "x86",
        ScanArch::X64 => "x64",
    }
}

impl PlaceVerdict {
    fn to_json(&self) -> Value {
        let mut out = Map::new();
        out.insert(
            "status".into(),
            json!(match self.status {
                ScanStatus::Clean => "clean",
                ScanStatus::Miss => "miss",
            }),
        );
        out.insert("arch".into(), json!(arch_word(self.arch)));
        out.insert("missingSymbols".into(), json!(self.missing_symbols));
        let versions: Map<String, Value> = self
            .interface_versions
            .iter()
            .map(|(family, version)| (family.clone(), json!(version)))
            .collect();
        out.insert("interfaceVersions".into(), Value::Object(versions));
        out.insert("stubbedInterfaces".into(), json!(self.stubbed_interfaces));
        out.insert(
            "shimExportSetVersion".into(),
            json!(shim_export_set_version()),
        );
        out.insert("scannedAt".into(), json!(self.scanned_at));
        match &self.managed_scan {
            Some(PlacedManagedScan::Mono {
                assemblies,
                unserved_family_imports,
            }) => {
                out.insert(
                    "managedScan".into(),
                    json!({
                        "kind": "mono",
                        "assemblies": assemblies,
                        "unservedFamilyImports": unserved_family_imports,
                    }),
                );
            }
            Some(PlacedManagedScan::Il2cpp) => {
                out.insert(
                    "managedScan".into(),
                    json!({ "kind": "il2cpp", "reason": IL2CPP_REASON }),
                );
            }
            None => {}
        }
        if let Some(fingerprints) = &self.original_fingerprints {
            let map: Map<String, Value> = fingerprints
                .iter()
                .map(|(key, f)| {
                    (
                        key.clone(),
                        json!({ "size": f.size as u64, "sha1": f.sha1 }),
                    )
                })
                .collect();
            out.insert("originalFingerprints".into(), Value::Object(map));
        }
        if !self.missing_imports.is_empty() {
            out.insert("missingImports".into(), json!(self.missing_imports));
        }
        if self.steamstub {
            out.insert("drmWrapper".into(), json!("steamstub"));
        }
        Value::Object(out)
    }
}

/// What a placement answers: the TypeScript `PlaceShimResult`.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceResult {
    pub status: PlaceStatus,
    pub shim_path: Option<PathBuf>,
    pub shim_paths: Option<Vec<PathBuf>>,
    /// `withheld` only: the dlls put back from `.gamelib-orig`.
    pub restored: Option<Vec<PathBuf>>,
    pub verdict: Option<PlaceVerdict>,
    /// `shim-not-built` only.
    pub arch: Option<ScanArch>,
    /// `error` only.
    pub error: Option<String>,
    /// The DRM stamp; absent until [`place_shim`] stamps a non-error result.
    pub stamp: Option<Stamp>,
}

impl PlaceResult {
    fn bare(status: PlaceStatus) -> PlaceResult {
        PlaceResult {
            status,
            shim_path: None,
            shim_paths: None,
            restored: None,
            verdict: None,
            arch: None,
            error: None,
            stamp: None,
        }
    }

    fn error(text: impl Into<String>) -> PlaceResult {
        PlaceResult {
            error: Some(text.into()),
            ..PlaceResult::bare(PlaceStatus::Error)
        }
    }

    fn not_built(arch: ScanArch) -> PlaceResult {
        PlaceResult {
            arch: Some(arch),
            ..PlaceResult::bare(PlaceStatus::ShimNotBuilt)
        }
    }

    fn all_paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.shim_path
            .iter()
            .chain(self.shim_paths.iter().flatten())
            .chain(self.restored.iter().flatten())
    }

    /// The wire answer. A path that is not UTF-8 cannot cross it (never a lossy wrong one): that answers an
    /// `error` result instead.
    pub fn to_json(&self) -> Value {
        if self.all_paths().any(|p| p.to_str().is_none()) {
            return json!({ "status": "error", "error": "A placed path is not valid UTF-8" });
        }
        let text = |p: &Path| json!(p.to_str().unwrap_or_default());
        let mut out = Map::new();
        out.insert("status".into(), json!(self.status.as_str()));
        if let Some(path) = &self.shim_path {
            out.insert("shimPath".into(), text(path));
        }
        if let Some(paths) = &self.shim_paths {
            out.insert(
                "shimPaths".into(),
                Value::Array(paths.iter().map(|p| text(p)).collect()),
            );
        }
        if let Some(paths) = &self.restored {
            out.insert(
                "restored".into(),
                Value::Array(paths.iter().map(|p| text(p)).collect()),
            );
        }
        if let Some(arch) = self.arch {
            out.insert("arch".into(), json!(arch_word(arch)));
        }
        if let Some(error) = &self.error {
            out.insert("error".into(), json!(error));
        }
        let mut verdict = self.verdict.clone();
        if let (Some(v), Some(stamp)) = (verdict.as_mut(), &self.stamp) {
            v.steamstub = stamp.drm_wrapper == Some(Wrapper::Steamstub);
        }
        if let Some(verdict) = &verdict {
            out.insert("verdict".into(), verdict.to_json());
        }
        if let Some(stamp) = &self.stamp {
            // `withDrmWrapper` leaves a `shim-not-built` result alone; only `drm` is attached to it.
            let shim_outcome = self.status != PlaceStatus::ShimNotBuilt;
            if shim_outcome {
                out.insert(
                    "exeArch".into(),
                    match stamp.exe_arch {
                        Some(arch) => json!(arch_word(arch)),
                        None => Value::Null,
                    },
                );
                if let Some(wrapper) = stamp.drm_wrapper {
                    out.insert("drmWrapper".into(), json!(wrapper.as_str()));
                }
            }
            match &stamp.drm {
                DrmSignal::Absent => {}
                DrmSignal::Clean => {
                    out.insert("drm".into(), Value::Null);
                }
                DrmSignal::Ceg(markers) => {
                    out.insert("drm".into(), json!({ "kind": "ceg", "markers": markers }));
                }
            }
        }
        Value::Object(out)
    }
}

// ---------------------------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------------------------

/// `NUMERIC_APP_ID`: `^\d+$`.
fn is_numeric_app_id(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// The ISO-8601 instant `Date.prototype.toISOString` writes, now.
fn iso_now() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    iso_from_millis(now.as_millis() as i64)
}

/// `YYYY-MM-DDTHH:MM:SS.mmmZ` of `ms` since the epoch (UTC).
pub fn iso_from_millis(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    let in_day = ms.rem_euclid(86_400_000);
    // Howard Hinnant's civil-from-days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        in_day / 3_600_000,
        in_day / 60_000 % 60,
        in_day / 1_000 % 60,
        in_day % 1_000
    )
}

/// The code Node's `Error` spells for an `io::ErrorKind` (the goldens record `Error: <EISDIR>`).
fn errno_word(kind: io::ErrorKind) -> &'static str {
    match kind {
        io::ErrorKind::IsADirectory => "EISDIR",
        io::ErrorKind::NotFound => "ENOENT",
        io::ErrorKind::PermissionDenied => "EACCES",
        io::ErrorKind::AlreadyExists => "EEXIST",
        io::ErrorKind::NotADirectory => "ENOTDIR",
        _ => "EIO",
    }
}

/// `String(error)` of the backup helper's failure, in the recorded spelling.
fn refusal_text(refusal: BackupRefusal) -> String {
    match refusal {
        BackupRefusal::OutsideBottle => "Error: backup path is outside the bridge bottle".into(),
        BackupRefusal::TargetIsSymlink => "Error: target is a symbolic link".into(),
        BackupRefusal::BackupNotRegular => {
            "Error: backup path exists and is not a regular file".into()
        }
        BackupRefusal::Unreadable(kind) | BackupRefusal::CopyFailed(kind) => {
            format!("Error: <{}>", errno_word(kind))
        }
    }
}

fn push_unique(list: &mut Vec<String>, item: String) {
    if !list.contains(&item) {
        list.push(item);
    }
}

fn unique(items: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        push_unique(&mut out, item);
    }
    out
}

/// True when `path` itself is a symbolic link (a dangling one included). A write through a link lands on
/// whatever it points at, which can be outside the bridge bottle: the shim is never written over one
/// (T-95-27). The TypeScript copied through it; no recorded case seeds one.
fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// The refusal a write over a symbolic link answers.
fn symlink_refusal(path: &Path) -> PlaceResult {
    log::warn!("steambridge: refused to write over a symbolic link (T-95-27)");
    PlaceResult::error(format!(
        "Refused to place over a symbolic link: \"{}\"",
        file_name_of(path)
    ))
}

/// G-95-2: the refusal a write batch answers once shutdown has begun. It is asked before a batch, never inside one
/// (95 IN-04): a quit stops the next batch from starting, and a started batch finishes inside the exit budget because
/// each write is atomic (one temp-plus-rename) and bounded. So a quit leaves no half-written file and no half-placed
/// set. Logs a reason word only.
fn quitting(ctx: &BridgeCtx) -> Option<PlaceResult> {
    if !ctx.shutdown.token().is_cancelled() {
        return None;
    }
    log::warn!("steambridge: shutdown has begun: not starting a write");
    Some(PlaceResult::error(
        "GameLib is quitting: the shim was not placed",
    ))
}

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A sink for a walk's cap warning: the fixed reason word only (T-28-04).
fn log_walk_warning(warning: WalkWarning) {
    log::warn!("steambridge: a walk hit its cap: {}", warning.reason());
}

// ---------------------------------------------------------------------------------------------
// The withhold rules (quick 261024-j4l)
// ---------------------------------------------------------------------------------------------

/// The required interface versions and stubbed families of the dll a verdict is written for.
type PrimaryEval = (Vec<(String, String)>, Vec<String>);

struct WithholdInput<'a> {
    bottle_dir: &'a Path,
    shim_targets: Vec<PathBuf>,
    arch: ScanArch,
    required: Vec<(String, String)>,
    stubbed_interfaces: Vec<String>,
    all_missing: Vec<String>,
    unservable: Vec<String>,
    scanned_at: &'a str,
    original_fingerprints: Option<BTreeMap<String, Fingerprint>>,
}

/// `withholdIfRestorable` (Phase 52 Plan 15): withhold only when every GameLib shim in scope can be restored
/// from a valid backup. Otherwise there is no game-original steam_api to fall back to, so `None`: the caller
/// refreshes the shim and reports placed-miss (a helper-less stale shim is the worse outcome).
fn withhold_if_restorable(ctx: &BridgeCtx, input: WithholdInput<'_>) -> Option<PlaceResult> {
    let restorable = input.shim_targets.iter().all(|t| {
        probe_original_backup(input.bottle_dir, &lexical_resolve(t)) == OriginalProbe::Restorable
    });
    if restorable {
        return Some(withhold(ctx, input));
    }
    log::warn!(
        "steambridge: cannot withhold the shim: the original steam_api is gone (no backup, or the backup was refused); refreshing the GameLib shim and launching through the bridge despite the gaps"
    );
    None
}

/// `withhold` (quick 261024-j4l): restores every GameLib-shim target in scope and returns the persisted `miss`
/// verdict. A restore that still fails is an error, never a withheld result.
///
/// WR-05 (95-16): two passes. Pass 1 only probes every target (a symlink at the leaf, a parent that
/// resolves outside the bottle, a backup that is not restorable) and answers the first failure before
/// anything is restored, so a set with one unrestorable target restores nothing. Pass 2 restores each, each
/// restore atomic ([`restore_original_if_backed_up`]). A mid-batch I/O failure in pass 2 is the one case
/// that can still leave a partial restore; it answers the same error. Between the two passes the shutdown
/// token is checked ([`quitting`]), so a quit refuses the whole batch rather than splitting it.
fn withhold(ctx: &BridgeCtx, input: WithholdInput<'_>) -> PlaceResult {
    let restore_failed = |resolved: &Path| {
        PlaceResult::error(format!(
            "Failed to restore the original {} from {ORIGINAL_BACKUP_SUFFIX}",
            file_name_of(resolved)
        ))
    };
    let resolved_targets: Vec<PathBuf> = input
        .shim_targets
        .iter()
        .map(|t| lexical_resolve(t))
        .collect();
    for resolved in &resolved_targets {
        if is_symlink(resolved) {
            return symlink_refusal(resolved);
        }
        if !parent_is_within_bottle(input.bottle_dir, resolved)
            || probe_original_backup(input.bottle_dir, resolved) != OriginalProbe::Restorable
        {
            return restore_failed(resolved);
        }
    }
    // G-95-2: after the probes, before any restore, so a cancel never splits the batch.
    if let Some(refused) = quitting(ctx) {
        return refused;
    }
    let mut restored: Vec<PathBuf> = Vec::new();
    for resolved in resolved_targets {
        if restore_original_if_backed_up(input.bottle_dir, &resolved) != RestoreOutcome::Restored {
            return restore_failed(&resolved);
        }
        restored.push(resolved);
    }
    log::warn!(
        "steambridge: withheld the shim: importer evidence names gaps the shim cannot serve; launching with the game's own steam_api, no helper"
    );
    PlaceResult {
        restored: Some(restored),
        verdict: Some(PlaceVerdict {
            status: ScanStatus::Miss,
            arch: input.arch,
            missing_symbols: unique(
                input
                    .all_missing
                    .iter()
                    .chain(input.unservable.iter())
                    .cloned(),
            ),
            interface_versions: input.required,
            stubbed_interfaces: input.stubbed_interfaces,
            scanned_at: input.scanned_at.to_string(),
            managed_scan: None,
            original_fingerprints: input.original_fingerprints,
            missing_imports: Vec::new(),
            steamstub: false,
        }),
        ..PlaceResult::bare(PlaceStatus::Withheld)
    }
}

/// The most a runner or a game's `steam_api.dll` is read whole for the runner-gap check (WR-04): the same
/// 512 MiB cap the rest of the crate's reads use.
const RUNNER_READ_MAX: u64 = DEFAULT_MAX_BYTES;

/// Reads `path` whole, but only when it is at most `max` bytes. The cap is applied to the bytes actually read
/// (`take(max + 1)`), not to a `metadata` length read earlier, so a file that grows between the two cannot
/// push past it. `None` for an unreadable file and for one over the cap.
fn read_capped(path: &Path, max: u64) -> Option<Vec<u8>> {
    let file = fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(max.checked_add(1)?)
        .read_to_end(&mut bytes)
        .ok()?;
    (u64::try_from(bytes.len()).ok()? <= max).then_some(bytes)
}

/// `findRuntimeRunnerGaps` (debug undertale-shim-placed-no-hello): the `SteamAPI_*` names a 32-bit runner
/// carries that the x86 shim cannot export, narrowed to what the game's own steam_api.dll exports (read
/// from the original, or its `.gamelib-orig` backup when the shim is already placed). Unreadable, or over
/// [`RUNNER_READ_MAX`]: none.
fn find_runtime_runner_gaps(
    exe: &Path,
    x86_entries: &[&RuntimeSteamApiDll],
    bottle_dir: &Path,
) -> Vec<String> {
    let read = || -> Option<Vec<String>> {
        let runner_names = extract_steam_api_names(&read_capped(exe, RUNNER_READ_MAX)?);
        if runner_names.is_empty() {
            return Some(Vec::new());
        }
        let mut original_exports = None;
        for entry in x86_entries {
            let original = if entry.is_gamelib_shim {
                let target = lexical_resolve(&entry.path);
                (probe_original_backup(bottle_dir, &target) == OriginalProbe::Restorable)
                    .then(|| backup_path_for(&entry.path))
            } else {
                Some(entry.path.clone())
            };
            let Some(original) = original else {
                continue;
            };
            original_exports = Some(extract_steam_api_names(&read_capped(
                &original,
                RUNNER_READ_MAX,
            )?));
            break;
        }
        Some(find_runner_unserved_exports(
            ScanArch::X86,
            &runner_names,
            original_exports.as_ref(),
        ))
    };
    read().unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// The placement
// ---------------------------------------------------------------------------------------------

/// What the guards proved, before any file is read.
struct Guarded {
    bottle_dir: PathBuf,
    exe: PathBuf,
}

/// The guards of `placeShimForGameInner`, in the TypeScript's order.
fn guard(ctx: &BridgeCtx, args: &PlaceArgs) -> Result<Guarded, Box<PlaceResult>> {
    if !is_numeric_app_id(&args.app_id) {
        log::warn!("steambridge: rejected a non-numeric app id; not placing a shim (T-24-06)");
        return Err(Box::new(PlaceResult::error("Invalid appId")));
    }
    let home = &ctx.paths.user_home;
    // quick/261016-u1w (D-B): default to THIS game's own bridge bottle, never the shared legacy name.
    let raw_bottle = args.bottle_name.clone().or_else(|| {
        find_bridge_install_bottle(home, &args.app_id)
            .or_else(|| bridge_bottle_name_for(&args.app_id))
    });
    let Some(bottle_name) = raw_bottle.as_deref().and_then(sanitize_bottle_name) else {
        log::error!("steambridge: rejected an unsafe bottle name (T-24-06)");
        return Err(Box::new(PlaceResult::error("Invalid bottle name")));
    };
    let bottle = lexical_resolve(&bottle_dir(home, bottle_name));
    let exe = lexical_resolve(Path::new(&args.game_exe_path));
    if !is_contained_within(&bottle, &exe) {
        log::warn!("steambridge: rejected a game exe path outside the bridge bottle (T-24-06)");
        return Err(Box::new(PlaceResult::error(
            "Game exe path is outside the bridge bottle",
        )));
    }
    Ok(Guarded {
        bottle_dir: bottle,
        exe,
    })
}

/// The bottles being placed into right now, and the condvar a waiting placement sleeps on (CR-01).
static PLACING: OnceLock<(Mutex<HashSet<PathBuf>>, Condvar)> = OnceLock::new();

/// CR-01, the concurrent route: the install follow-up and a launch can place for one title at once on
/// separate threads, and two interleaved placements can each take the other's half-written file for the game
/// original. One placement per bottle at a time: `acquire` waits while another holds the bottle and `Drop`
/// frees it and wakes the waiters.
///
/// The key is the guarded bottle directory, and every bridge title has its own per-game bottle, so per bottle
/// is per title: two titles never wait on each other. The wait has no timeout. A placement is bounded (the
/// walks are capped at 512 PEs), so a waiter waits at most one placement. Poison-tolerant, as gamelib-core's
/// shutdown registry is: a panic in a placement must not wedge every later one.
///
/// G-95-2 (95-18): the wait still has no timeout of its own. Every [`quitting`] check runs AFTER the lock is
/// taken, and `place_shim` checks once right after acquiring it, so a placement that waited across a quit
/// refuses instead of writing. A waiter is bounded by the holder, which starts no further write batch once a
/// quit has begun and finishes a started one (95 IN-04).
struct PlacementLock {
    key: PathBuf,
}

impl PlacementLock {
    fn acquire(key: &Path) -> Self {
        let (held, freed) = PLACING.get_or_init(|| (Mutex::new(HashSet::new()), Condvar::new()));
        let mut bottles = held.lock().unwrap_or_else(|e| e.into_inner());
        while bottles.contains(key) {
            bottles = freed.wait(bottles).unwrap_or_else(|e| e.into_inner());
        }
        bottles.insert(key.to_path_buf());
        Self {
            key: key.to_path_buf(),
        }
    }
}

impl Drop for PlacementLock {
    fn drop(&mut self) {
        if let Some((held, freed)) = PLACING.get() {
            held.lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&self.key);
            freed.notify_all();
        }
    }
}

/// `placeShimForGame`: places the shim for `args.app_id`'s game exe (see the module docs), then stamps a
/// non-error result with the DRM facts. Never panics; every refusal is a typed result. The per-bottle
/// placement lock is taken after the guards (they read nothing) and held to the end of the DRM stamp, so the
/// shim check, the backup and the copy of one placement never interleave with another's (CR-01).
pub fn place_shim(ctx: &BridgeCtx, args: &PlaceArgs) -> PlaceResult {
    let guarded = match guard(ctx, args) {
        Ok(guarded) => guarded,
        Err(refused) => return *refused,
    };
    let _placing = PlacementLock::acquire(&guarded.bottle_dir);
    // G-95-2: a placement that waited on the lock across a quit refuses instead of writing.
    if let Some(refused) = quitting(ctx) {
        return refused;
    }
    let mut result = place_inner(ctx, args, &guarded);
    if result.status != PlaceStatus::Error {
        result.stamp = Some(stamp_for(ctx, &guarded.bottle_dir, &guarded.exe));
    }
    result
}

fn source_for(ctx: &BridgeCtx, name: &str) -> PathBuf {
    if name == BRIDGE_SHIM64_FILENAME {
        ctx.paths.built_shim64.clone()
    } else {
        ctx.paths.built_shim86.clone()
    }
}

/// 95 IN-03: the import scan's own error text, without the exe path some of them quote. A text with no quote and no
/// path separator names nothing and passes unchanged.
fn scan_error_text(text: &str) -> &str {
    if text.starts_with("could not read") {
        "The game exe could not be read"
    } else if text.starts_with("not a parseable PE") {
        "The game exe is not a parseable PE"
    } else if text.contains(['"', '/', '\\']) {
        "Rust scan failed"
    } else {
        text
    }
}

/// `placeShimForGameInner`, after the guards.
fn place_inner(ctx: &BridgeCtx, args: &PlaceArgs, g: &Guarded) -> PlaceResult {
    let app_id = args.app_id.as_str();
    // Scan FIRST: the arch (and therefore the target filename) is not known until the exe's own import
    // table says so.
    let imports = match ctx.scans.steam_api_imports(&g.exe, app_id) {
        Ok(reply) => reply,
        Err(error) => {
            log::warn!("steambridge: the import scan failed");
            return PlaceResult::error(format!("Rust scan failed: Error: {error}"));
        }
    };
    if imports["status"].as_str() == Some("error") {
        return PlaceResult::error(scan_error_text(
            imports["error"].as_str().unwrap_or("Rust scan failed"),
        ));
    }
    let scanned_at = iso_now();
    let strings = |key: &str| -> Vec<String> {
        imports[key]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    let arch = match imports["arch"].as_str() {
        Some("x86") => ScanArch::X86,
        Some("x64") => ScanArch::X64,
        _ => return place_runtime_or_none(ctx, args, g, &scanned_at),
    };
    place_imported(
        ctx,
        args,
        g,
        arch,
        strings("symbols"),
        strings("delaySymbols"),
        &scanned_at,
    )
}

/// The exe imports nothing from `steam_api(64).dll`: the install-root walk (CR-04).
fn place_runtime_or_none(
    ctx: &BridgeCtx,
    args: &PlaceArgs,
    g: &Guarded,
    scanned_at: &str,
) -> PlaceResult {
    let walk_root = resolve_walk_root(
        &g.bottle_dir,
        &g.exe,
        args.game_install_root.as_deref().map(Path::new),
    );
    let unreal = find_unreal_layout(&g.bottle_dir, g.exe.parent().unwrap_or(Path::new("")));
    let extra_roots: Vec<PathBuf> = unreal
        .as_ref()
        .and_then(|u| u.steamworks_dir.clone())
        .into_iter()
        .collect();
    let runtime = find_runtime_loaded_steam_api_dlls(&walk_root, &extra_roots);
    if runtime.is_empty() {
        log::info!("steambridge: the exe imports nothing from steam_api(64).dll: no-steam-api");
        return PlaceResult {
            verdict: Some(PlaceVerdict {
                status: ScanStatus::Clean,
                // No import at all means arch is moot; x86 is the harmless default (never consulted by any caller
                // for a `no-steam-api` verdict).
                arch: ScanArch::X86,
                missing_symbols: Vec::new(),
                interface_versions: Vec::new(),
                stubbed_interfaces: Vec::new(),
                scanned_at: scanned_at.to_string(),
                managed_scan: None,
                original_fingerprints: None,
                missing_imports: Vec::new(),
                steamstub: false,
            }),
            ..PlaceResult::bare(PlaceStatus::NoSteamApi)
        };
    }
    place_runtime_loaded(ctx, args, g, scanned_at, &walk_root, unreal, runtime)
}

/// Copies the built shim over each of `dlls`, the runtime-loaded batch, backing up a game original first. Answers the
/// refusal that stopped the batch, or `None` when every dll was done. It never reads the shutdown token: the caller
/// checks [`quitting`] once before the batch, so a started batch finishes (95 IN-04).
fn copy_over_runtime_loaded<'a>(
    ctx: &BridgeCtx,
    bottle_dir: &Path,
    dlls: impl IntoIterator<Item = &'a RuntimeSteamApiDll>,
) -> Option<PlaceResult> {
    for dll in dlls {
        let target = lexical_resolve(&dll.path);
        // T-oq7-03: every copy target must sit inside the bridge bottle.
        if !is_contained_within(bottle_dir, &target) {
            log::warn!(
                "steambridge: refused to place over a dll outside the bridge bottle (T-oq7-03)"
            );
            return Some(PlaceResult::error(
                "Runtime-loaded dll path is outside the bridge bottle",
            ));
        }
        if is_symlink(&target) {
            return Some(symlink_refusal(&target));
        }
        // CR-02: the walk starts at the exe's folder, which may itself be a link out of the bottle.
        if !parent_is_within_bottle(bottle_dir, &target) {
            log::warn!(
                "steambridge: refused to place over a dll whose folder resolves outside the bridge bottle (CR-02)"
            );
            return Some(PlaceResult::error(
                "Runtime-loaded dll path is outside the bridge bottle",
            ));
        }
        if !dll.is_gamelib_shim {
            if let Err(refusal) = backup_original_before_overwrite(bottle_dir, &target) {
                return Some(PlaceResult::error(format!(
                    "Failed to back up the original {}: {}",
                    dll.name,
                    refusal_text(refusal)
                )));
            }
        }
        if let Err(error) = write_file_atomically(&source_for(ctx, &dll.name), &target) {
            log::error!("steambridge: copying the shim over a runtime-loaded dll failed");
            return Some(PlaceResult::error(format!(
                "Failed to place shim: Error: <{}>",
                errno_word(error.kind())
            )));
        }
    }
    None
}

/// The runtime-loaded branch: the exe imports nothing but the install tree ships `steam_api(64).dll`.
fn place_runtime_loaded(
    ctx: &BridgeCtx,
    args: &PlaceArgs,
    g: &Guarded,
    scanned_at: &str,
    walk_root: &Path,
    unreal: Option<UnrealLayout>,
    runtime: Vec<RuntimeSteamApiDll>,
) -> PlaceResult {
    let app_id = args.app_id.as_str();
    let bottle_dir = g.bottle_dir.as_path();
    let exe = g.exe.as_path();
    let first_path = runtime[0].path.clone();
    let names: Vec<&str> = [BRIDGE_SHIM_FILENAME, BRIDGE_SHIM64_FILENAME]
        .into_iter()
        .filter(|n| runtime.iter().any(|d| d.name == *n))
        .collect();
    let resolved_paths = |dlls: &[&RuntimeSteamApiDll]| -> Vec<PathBuf> {
        dlls.iter().map(|d| lexical_resolve(&d.path)).collect()
    };
    let all_dlls: Vec<&RuntimeSteamApiDll> = runtime.iter().collect();

    // Debug undertale-shim-placed-no-hello: a 32-bit runner that resolves SteamAPI_* by name from a
    // runtime-loaded steam_api.dll gets NULL for every name the hand-pinned x86 shim does not export, so init
    // never reaches the shim and the helper never hears HELLO (D-53-09 x86 gap). Withhold like Cat Quest:
    // restore any placed shim from .gamelib-orig and launch direct. Runs before the idempotent no-op so an
    // already-placed shim is restored, not left in place. x64 is unchanged.
    let x86_entries: Vec<&RuntimeSteamApiDll> = runtime
        .iter()
        .filter(|d| d.name == BRIDGE_SHIM_FILENAME)
        .collect();
    if !x86_entries.is_empty() && read_file_effective_arch(exe) == Some(ScanArch::X86) {
        let runner_gaps = find_runtime_runner_gaps(exe, &x86_entries, bottle_dir);
        if !runner_gaps.is_empty() {
            let withheld = withhold_if_restorable(
                ctx,
                WithholdInput {
                    bottle_dir,
                    shim_targets: x86_entries
                        .iter()
                        .filter(|d| d.is_gamelib_shim)
                        .map(|d| d.path.clone())
                        .collect(),
                    arch: ScanArch::X86,
                    required: Vec::new(),
                    stubbed_interfaces: Vec::new(),
                    all_missing: runner_gaps,
                    unservable: Vec::new(),
                    scanned_at,
                    original_fingerprints: collect_original_fingerprints(
                        bottle_dir,
                        &resolved_paths(&all_dlls),
                    ),
                },
            );
            if let Some(withheld) = withheld {
                return withheld;
            }
        }
    }

    // A non-shim entry needs a built source to be replaced; refuse before copying anything if one is missing.
    for dll in &runtime {
        if !dll.is_gamelib_shim && !source_for(ctx, &dll.name).exists() {
            log::info!("steambridge: the built shim is not present yet for a runtime-loaded dll");
            return PlaceResult::not_built(if dll.name == BRIDGE_SHIM64_FILENAME {
                ScanArch::X64
            } else {
                ScanArch::X86
            });
        }
    }

    // Entries that need a (re)copy: every game-original dll, plus any GameLib shim that is no longer
    // byte-identical to the current build. (A shim entry whose source is not built cannot be refreshed;
    // leave it.)
    let to_copy: Vec<&RuntimeSteamApiDll> = runtime
        .iter()
        .filter(|d| {
            if !d.is_gamelib_shim {
                return true;
            }
            let source = source_for(ctx, &d.name);
            source.exists() && !is_byte_identical(&d.path, &source)
        })
        .collect();

    // quick 261023-ue0: every live shim is reported, including already-current ones.
    let all_shim_paths = resolved_paths(&all_dlls);
    let persisted = persisted_fingerprints(args);
    let backup_changed = to_copy.is_empty()
        && backup_fingerprint_changed(bottle_dir, &all_shim_paths, persisted.as_ref());
    if to_copy.is_empty() && !backup_changed {
        // Every entry is a current GameLib shim: a prior placed-miss. Never downgrade to `no-steam-api`
        // (that would overwrite the persisted miss and its marker); no verdict, the caller keeps its own.
        log::info!("steambridge: runtime-loaded shim(s) already present and current (idempotent)");
        return PlaceResult {
            shim_path: Some(first_path),
            shim_paths: Some(all_shim_paths),
            ..PlaceResult::bare(PlaceStatus::AlreadyPlaced)
        };
    }

    // quick 261024-i94: evaluate per shipped dll BEFORE the copy loop (the original dlls' version strings
    // must be read before they are overwritten). Importers of the other arch than the launch exe never load,
    // so they are ignored; an unknown launch arch evaluates all. quick 261026-lif: fingerprint every original
    // BEFORE any overwrite.
    let original_fingerprints = collect_original_fingerprints(bottle_dir, &all_shim_paths);
    let launch_name = match read_file_effective_arch(exe) {
        Some(ScanArch::X64) => Some(BRIDGE_SHIM64_FILENAME),
        Some(ScanArch::X86) => Some(BRIDGE_SHIM_FILENAME),
        None => None,
    };
    let considered: Vec<&str> = match launch_name {
        Some(name) if names.contains(&name) => vec![name],
        _ => names.clone(),
    };
    let shipping: Vec<PathBuf> = unreal
        .as_ref()
        .map(|u| u.shipping_exes.clone())
        .unwrap_or_default();
    let importers = find_steam_api_importer_pes(
        ctx.scans.as_ref(),
        app_id,
        walk_root,
        exe,
        &shipping,
        &mut log_walk_warning,
    );

    let mut combined_missing: Vec<String> = Vec::new();
    let mut delay_missing_all: Vec<String> = Vec::new();
    let mut blocking_all: Vec<String> = Vec::new();
    let mut non_core_all: Vec<String> = Vec::new();
    let mut missing_imports: Vec<String> = Vec::new();
    let mut unserved_managed: Vec<(&str, usize)> = Vec::new();
    let mut primary_eval: Option<PrimaryEval> = None;
    let primary_name = if considered.contains(&BRIDGE_SHIM64_FILENAME) {
        BRIDGE_SHIM64_FILENAME
    } else {
        BRIDGE_SHIM_FILENAME
    };
    // D-53-04 (amended): Mono assemblies' steam_api DllImports. P/Invoke binds lazily, so these names are
    // placed-anyway evidence (D-51-05): they join `merged` for the coverage verdict but are never added to
    // `delay_missing_all` (that is importer-PE delay evidence only).
    let mut managed_by_name: Vec<(&str, ManagedScanResult)> = Vec::new();
    for name in considered.iter().copied() {
        let name_arch = if name == BRIDGE_SHIM64_FILENAME {
            ScanArch::X64
        } else {
            ScanArch::X86
        };
        let for_name: Vec<&SteamApiImporterPe> =
            importers.iter().filter(|i| i.arch == name_arch).collect();
        let managed = scan_managed_steam_api(exe, bottle_dir, name_arch, &mut log_walk_warning);
        let (managed_required, unserved_count) = match &managed {
            ManagedScanResult::Mono { symbols, .. } => {
                let part = partition_managed_imports(symbols, served_families_for(name_arch));
                (part.required, part.unserved_family_count)
            }
            _ => (Vec::new(), 0),
        };
        if let ManagedScanResult::Mono { .. } = managed {
            unserved_managed.push((name, unserved_count));
        }
        let managed_versions: Option<Vec<String>> = match &managed {
            ManagedScanResult::Mono {
                version_strings, ..
            } => Some(version_strings.clone()),
            _ => None,
        };
        if !matches!(managed, ManagedScanResult::None) {
            managed_by_name.push((name, managed));
        }
        if for_name.is_empty() && managed_required.is_empty() {
            combined_missing.push(format!("{name}@runtime-loaded"));
            continue;
        }
        let merged: Vec<String> = unique(
            for_name
                .iter()
                .flat_map(|i| i.symbols.iter().cloned())
                .chain(managed_required.iter().cloned()),
        );
        let original = runtime
            .iter()
            .find(|d| d.name == name && !d.is_gamelib_shim);
        let shim_entry = runtime.iter().find(|d| d.name == name && d.is_gamelib_shim);
        let backed_shim = if original.is_none() {
            shim_entry.filter(|e| {
                probe_original_backup(bottle_dir, &lexical_resolve(&e.path))
                    == OriginalProbe::Restorable
            })
        } else {
            None
        };
        let dll_versions: Vec<String> = if let Some(original) = original {
            read_versions_or_empty(&original.path)
        } else if let Some(backed) = backed_shim {
            read_versions_or_empty(&backup_path_for(&backed.path))
        } else {
            args.persisted_interface_versions
                .iter()
                .flat_map(|m| m.values().cloned())
                .collect()
        };
        let exe_versions: Vec<String> = if uses_runtime_interface_lookup(&merged) {
            for_name
                .iter()
                .flat_map(|i| read_versions_or_empty(&i.path))
                .collect()
        } else {
            Vec::new()
        };
        // Resolved open question 2: a Managed dir's UTF-16 constants alone form the pool (the Valve dll
        // carries many versions per family).
        let pool = select_interface_version_pool(
            managed_versions.as_deref(),
            &dll_versions,
            &exe_versions,
        );
        let resolved =
            resolve_required_interface_versions(&merged, &pool.dll_versions, &pool.exe_versions);
        let coverage = evaluate_shim_coverage(&CoverageInput {
            arch: name_arch,
            symbols: &merged,
            required_interface_versions: &resolved.required,
            version_problems: &resolved.problems,
        });
        combined_missing.extend(coverage.missing_symbols.iter().cloned());
        let imported: Vec<String> = unique(for_name.iter().flat_map(|i| i.symbols.iter().cloned()));
        for symbol in uncovered(name_arch, &imported) {
            push_unique(&mut missing_imports, symbol);
        }
        // quick 261024-j4l: guard inputs, importer evidence only (this block is past the marker-only
        // `continue`).
        let delay_set: Vec<&String> = for_name
            .iter()
            .flat_map(|i| i.delay_symbols.iter())
            .collect();
        delay_missing_all.extend(
            coverage
                .missing_symbols
                .iter()
                .filter(|m| delay_set.contains(m))
                .cloned(),
        );
        let classified =
            classify_unservable_interface_versions(name_arch, &merged, &resolved.required);
        blocking_all.extend(classified.blocking);
        non_core_all.extend(classified.non_core);
        if name == primary_name {
            primary_eval = Some((resolved.required.clone(), coverage.stubbed_interfaces));
        }
    }

    let (primary_required, primary_stubbed) = primary_eval.clone().unwrap_or_default();
    let primary_arch = if primary_name == BRIDGE_SHIM64_FILENAME {
        ScanArch::X64
    } else {
        ScanArch::X86
    };

    if !delay_missing_all.is_empty() || !blocking_all.is_empty() {
        let withheld = withhold_if_restorable(
            ctx,
            WithholdInput {
                bottle_dir,
                shim_targets: runtime
                    .iter()
                    .filter(|d| d.is_gamelib_shim)
                    .map(|d| d.path.clone())
                    .collect(),
                arch: primary_arch,
                required: primary_required.clone(),
                stubbed_interfaces: primary_stubbed.clone(),
                all_missing: combined_missing.clone(),
                unservable: unique(blocking_all.iter().chain(non_core_all.iter()).cloned()),
                scanned_at,
                original_fingerprints: original_fingerprints.clone(),
            },
        );
        if let Some(withheld) = withheld {
            return withheld;
        }
        // Refresh path: name every gap in the placed-miss verdict.
        for gap in delay_missing_all.iter().chain(blocking_all.iter()) {
            push_unique(&mut combined_missing, gap.clone());
        }
    }
    // quick 261026-mhg: non-core gaps never withhold; name them in the placed-miss verdict.
    if !non_core_all.is_empty() {
        for gap in &non_core_all {
            push_unique(&mut combined_missing, gap.clone());
        }
        log::info!(
            "steambridge: placing the shim despite non-core unservable interface versions answered by the x64 null object (quick 261026-mhg)"
        );
    }

    // 95 IN-04: one check for the whole batch, never one per dll.
    if !to_copy.is_empty() {
        if let Some(refused) = quitting(ctx) {
            return refused;
        }
    }
    if let Some(refused) = copy_over_runtime_loaded(ctx, bottle_dir, to_copy.iter().copied()) {
        return refused;
    }

    // 53-13 WR-05: one dll key feeds both assemblies and unservedFamilyImports.
    let managed_key: Option<&str> = managed_by_name
        .iter()
        .find(|(name, _)| *name == primary_name)
        .or_else(|| managed_by_name.first())
        .map(|(name, _)| *name);
    let managed_scan = managed_key.and_then(|key| {
        let scan = managed_by_name.iter().find(|(name, _)| *name == key)?;
        match &scan.1 {
            ManagedScanResult::Mono { assemblies, .. } => Some(PlacedManagedScan::Mono {
                assemblies: *assemblies,
                unserved_family_imports: unserved_managed
                    .iter()
                    .find(|(name, _)| *name == key)
                    .map_or(0, |(_, count)| *count),
            }),
            ManagedScanResult::Il2cpp => Some(PlacedManagedScan::Il2cpp),
            ManagedScanResult::None => None,
        }
    });
    let verdict = |status: ScanStatus, missing: Vec<String>| PlaceVerdict {
        status,
        arch: primary_arch,
        missing_symbols: missing,
        interface_versions: primary_required.clone(),
        stubbed_interfaces: primary_stubbed.clone(),
        scanned_at: scanned_at.to_string(),
        managed_scan: managed_scan.clone(),
        original_fingerprints: original_fingerprints.clone(),
        missing_imports: missing_imports.clone(),
        steamstub: false,
    };
    if combined_missing.is_empty() {
        log::info!("steambridge: runtime-loaded steam_api covered by importer PE(s); shim placed (quick 261024-i94)");
        return PlaceResult {
            shim_path: Some(lexical_resolve(&first_path)),
            shim_paths: Some(all_shim_paths),
            verdict: Some(verdict(ScanStatus::Clean, Vec::new())),
            ..PlaceResult::bare(PlaceStatus::Placed)
        };
    }
    log::warn!(
        "steambridge: the launch exe imports no steam_api but the install tree ships one: runtime-loaded, recording a miss and placing the shim anyway (quick 261023-oq7, CR-04)"
    );
    PlaceResult {
        shim_paths: Some(all_shim_paths),
        verdict: Some(verdict(ScanStatus::Miss, combined_missing)),
        ..PlaceResult::bare(PlaceStatus::PlacedMiss)
    }
}

/// The persisted fingerprints in the verdict's own type.
fn persisted_fingerprints(args: &PlaceArgs) -> Option<BTreeMap<String, Fingerprint>> {
    args.persisted_original_fingerprints.as_ref().map(|m| {
        m.iter()
            .map(|(key, f)| {
                (
                    key.clone(),
                    Fingerprint {
                        size: f.size as f64,
                        sha1: f.sha1.clone(),
                    },
                )
            })
            .collect()
    })
}

/// The exe imports `steam_api(64).dll`: the arch decides the file name.
fn place_imported(
    ctx: &BridgeCtx,
    args: &PlaceArgs,
    g: &Guarded,
    arch: ScanArch,
    import_symbols: Vec<String>,
    import_delay_symbols: Vec<String>,
    scanned_at: &str,
) -> PlaceResult {
    let app_id = args.app_id.as_str();
    let bottle_dir = g.bottle_dir.as_path();
    let exe = g.exe.as_path();
    let filename = if arch == ScanArch::X64 {
        BRIDGE_SHIM64_FILENAME
    } else {
        BRIDGE_SHIM_FILENAME
    };
    let shim_path = exe.parent().unwrap_or(Path::new("")).join(filename);
    let shim_source = source_for(ctx, filename);

    if !shim_source.exists() {
        // Dev-time expected state (x86), or simply "not shipped yet" (x64, D-51-13). NOT an error: a typed
        // result the caller (and the route resolver, via the persisted verdict) can surface distinctly.
        log::info!("steambridge: the built shim is not present yet");
        return PlaceResult::not_built(arch);
    }

    // Identity guard (D-UAT-24-04): the shim is already OURS iff a file is present at shim_path AND it is
    // byte-identical to the built shim; only then is placement a true no-op, with no verdict.
    let persisted = persisted_fingerprints(args);
    if shim_path.exists()
        && is_byte_identical(&shim_path, &shim_source)
        && !backup_fingerprint_changed(
            bottle_dir,
            std::slice::from_ref(&shim_path),
            persisted.as_ref(),
        )
    {
        log::info!("steambridge: shim already present and byte-identical (idempotent, no-op)");
        return PlaceResult {
            shim_path: Some(shim_path),
            ..PlaceResult::bare(PlaceStatus::AlreadyPlaced)
        };
    }

    // CR-02: a directory link inside the bottle can carry the exe's folder outside it, and the lexical guard
    // cannot see that. The folder is resolved through links before anything is read or written. The text names
    // no path (IN-03); only the reason word is logged (T-28-04).
    if !parent_is_within_bottle(bottle_dir, &shim_path) {
        log::warn!("steambridge: refused to place: the game folder resolves outside the bridge bottle (CR-02)");
        return PlaceResult::error(
            "Refused to place: the game folder resolves outside the bridge bottle",
        );
    }
    // A link at the target is refused before anything is read or written: the copy would land on whatever it
    // points at (T-95-27). A link to a byte-identical file was the no-op above.
    if is_symlink(&shim_path) {
        return symlink_refusal(&shim_path);
    }

    // quick 261024-i94: other same-arch PEs in the install tree (Grim Dawn's Engine.dll) import steam_api
    // too: merge their imports into the required set. Runs only here, after the already-placed no-op.
    let importer_root = resolve_walk_root(
        bottle_dir,
        exe,
        args.game_install_root.as_deref().map(Path::new),
    );
    let importers: Vec<SteamApiImporterPe> = find_steam_api_importer_pes(
        ctx.scans.as_ref(),
        app_id,
        &importer_root,
        exe,
        &[],
        &mut log_walk_warning,
    )
    .into_iter()
    .filter(|i| i.arch == arch)
    .collect();
    let symbols: Vec<String> = unique(
        import_symbols
            .iter()
            .cloned()
            .chain(importers.iter().flat_map(|i| i.symbols.iter().cloned())),
    );
    if !importers.is_empty() {
        log::info!(
            "steambridge: merged steam_api imports from the importer PEs of the install tree"
        );
    }
    let target_exists = shim_path.exists();
    // A read race falls through to "not a GameLib shim", the safe default.
    let target_is_shim = target_exists && is_gamelib_shim_file(&shim_path).unwrap_or(false);

    // D-51-07: capture interface versions from the game's ORIGINAL dll (the file at shim_path, read BEFORE
    // it is overwritten) unless it is already one of OUR shims, in which case the caller's persisted verdict
    // is the only source left.
    let target_backup_restorable = target_is_shim
        && probe_original_backup(bottle_dir, &lexical_resolve(&shim_path))
            == OriginalProbe::Restorable;
    // quick 261026-lif: fingerprint the original BEFORE it is overwritten.
    let original_fingerprints = if target_exists {
        collect_original_fingerprints(bottle_dir, std::slice::from_ref(&shim_path))
    } else {
        None
    };
    let dll_versions: Vec<String> = if target_is_shim {
        if target_backup_restorable {
            read_versions_or_empty(&backup_path_for(&shim_path))
        } else {
            args.persisted_interface_versions
                .iter()
                .flat_map(|m| m.values().cloned())
                .collect()
        }
    } else if target_exists {
        read_versions_or_empty(&shim_path)
    } else {
        Vec::new()
    };
    let exe_versions: Vec<String> = if uses_runtime_interface_lookup(&symbols) {
        read_versions_or_empty(exe)
            .into_iter()
            .chain(
                importers
                    .iter()
                    .flat_map(|i| read_versions_or_empty(&i.path)),
            )
            .collect()
    } else {
        Vec::new()
    };
    let resolved = resolve_required_interface_versions(&symbols, &dll_versions, &exe_versions);
    let coverage = evaluate_shim_coverage(&CoverageInput {
        arch,
        symbols: &symbols,
        required_interface_versions: &resolved.required,
        version_problems: &resolved.problems,
    });

    // quick 261024-j4l: importer evidence naming a delay-imported miss or an unservable interface version
    // withholds the shim (before any backup or overwrite); a GameLib shim already on disk is restored from
    // its backup.
    let delay_set: Vec<&String> = import_delay_symbols
        .iter()
        .chain(importers.iter().flat_map(|i| i.delay_symbols.iter()))
        .collect();
    let delay_missing: Vec<String> = coverage
        .missing_symbols
        .iter()
        .filter(|m| delay_set.contains(m))
        .cloned()
        .collect();
    let classified = classify_unservable_interface_versions(arch, &symbols, &resolved.required);
    let mut refresh_gaps: Vec<String> = Vec::new();
    if !delay_missing.is_empty() || !classified.blocking.is_empty() {
        // WR-11: withhold only when a target exists; with no file there is no game steam_api to fall back
        // to, so the gaps join refresh_gaps and the shim is placed (placed-miss).
        let withheld = if target_exists {
            withhold_if_restorable(
                ctx,
                WithholdInput {
                    bottle_dir,
                    shim_targets: if target_is_shim {
                        vec![shim_path.clone()]
                    } else {
                        Vec::new()
                    },
                    arch,
                    required: resolved.required.clone(),
                    stubbed_interfaces: coverage.stubbed_interfaces.clone(),
                    all_missing: coverage.missing_symbols.clone(),
                    unservable: classified
                        .blocking
                        .iter()
                        .chain(classified.non_core.iter())
                        .cloned()
                        .collect(),
                    scanned_at,
                    original_fingerprints: original_fingerprints.clone(),
                },
            )
        } else {
            None
        };
        if let Some(withheld) = withheld {
            return withheld;
        }
        refresh_gaps.extend(delay_missing.iter().cloned());
        refresh_gaps.extend(classified.blocking.iter().cloned());
    }
    // quick 261026-mhg: non-core gaps never withhold; name them in the verdict.
    refresh_gaps.extend(classified.non_core.iter().cloned());
    if !classified.non_core.is_empty() {
        log::info!(
            "steambridge: placing the shim despite non-core unservable interface versions answered by the x64 null object (quick 261026-mhg)"
        );
    }
    let placed_missing = unique(
        coverage
            .missing_symbols
            .iter()
            .cloned()
            .chain(refresh_gaps.iter().cloned()),
    );

    // G-95-2: before the backup-and-copy block.
    if let Some(refused) = quitting(ctx) {
        return refused;
    }
    if target_exists && !target_is_shim {
        if let Err(refusal) = backup_original_before_overwrite(bottle_dir, &shim_path) {
            return PlaceResult::error(format!(
                "Failed to back up the original {filename}: {}",
                refusal_text(refusal)
            ));
        }
    }
    if let Err(error) = write_file_atomically(&shim_source, &shim_path) {
        log::error!("steambridge: copying the shim failed");
        return PlaceResult::error(format!(
            "Failed to place shim: Error: <{}>",
            errno_word(error.kind())
        ));
    }

    let verdict = |status: ScanStatus, missing: Vec<String>| PlaceVerdict {
        status,
        arch,
        missing_symbols: missing,
        interface_versions: resolved.required.clone(),
        stubbed_interfaces: coverage.stubbed_interfaces.clone(),
        scanned_at: scanned_at.to_string(),
        managed_scan: None,
        original_fingerprints: original_fingerprints.clone(),
        missing_imports: uncovered(arch, &symbols),
        steamstub: false,
    };
    if !placed_missing.is_empty() {
        log::warn!(
            "steambridge: shim coverage miss: placing anyway (quick 261023-oq7). A static-import miss is expected to fail at load with a Windows entry-point error"
        );
        return PlaceResult {
            shim_paths: Some(vec![shim_path]),
            verdict: Some(verdict(ScanStatus::Miss, placed_missing)),
            ..PlaceResult::bare(PlaceStatus::PlacedMiss)
        };
    }
    log::info!(
        "steambridge: {} the shim ({} imported symbol(s) covered)",
        if target_exists { "overwrote" } else { "placed" },
        symbols.len()
    );
    PlaceResult {
        shim_path: Some(shim_path),
        verdict: Some(verdict(ScanStatus::Clean, Vec::new())),
        ..PlaceResult::bare(PlaceStatus::Placed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capped_read_refuses_a_file_over_the_cap_and_reads_one_at_it() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("runner.exe");
        fs::write(&path, vec![b'x'; 64]).expect("write");
        assert_eq!(read_capped(&path, 64).map(|bytes| bytes.len()), Some(64));
        assert!(read_capped(&path, 63).is_none());
        assert!(read_capped(&dir.path().join("missing.exe"), 64).is_none());
    }

    #[test]
    fn a_runner_over_the_read_cap_is_unreadable_not_loaded_whole() {
        // WR-04: `find_runtime_runner_gaps` answers "none" for an unreadable runner. A sparse file one byte
        // over the cap proves the cap is applied (the old `fs::read` would have tried to allocate it).
        let dir = tempfile::tempdir().expect("tempdir");
        let exe = dir.path().join("runner.exe");
        let file = fs::File::create(&exe).expect("create");
        file.set_len(RUNNER_READ_MAX + 1).expect("sparse");
        assert!(find_runtime_runner_gaps(&exe, &[], dir.path()).is_empty());
        assert!(read_capped(&exe, RUNNER_READ_MAX).is_none());
    }

    #[test]
    fn the_iso_instant_is_javascripts() {
        assert_eq!(iso_from_millis(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(
            iso_from_millis(1_795_521_600_000),
            "2026-11-24T12:00:00.000Z"
        );
        assert_eq!(iso_from_millis(951_782_400_123), "2000-02-29T00:00:00.123Z");
        assert_eq!(iso_from_millis(-1), "1969-12-31T23:59:59.999Z");
        assert_eq!(iso_now().len(), 24);
    }

    #[test]
    fn an_app_id_is_digits_only() {
        assert!(is_numeric_app_id("206060"));
        assert!(!is_numeric_app_id(""));
        assert!(!is_numeric_app_id("7x"));
        assert!(!is_numeric_app_id("-1"));
        assert!(!is_numeric_app_id("１２"));
    }

    #[test]
    fn the_args_bounds_count_utf16_units() {
        let base = |app_id: &str| PlaceArgs {
            app_id: app_id.to_string(),
            game_exe_path: "/b/g.exe".to_string(),
            bottle_name: None,
            persisted_interface_versions: None,
            persisted_original_fingerprints: None,
            game_install_root: None,
        };
        assert!(base(&"9".repeat(APP_ID_MAX)).within_bounds());
        assert!(!base(&"9".repeat(APP_ID_MAX + 1)).within_bounds());
        // An astral character is two units.
        let mut astral = base("1");
        astral.bottle_name = Some("\u{1F600}".repeat(BOTTLE_NAME_MAX / 2 + 1));
        assert!(!astral.within_bounds());
        astral.bottle_name = Some("\u{1F600}".repeat(BOTTLE_NAME_MAX / 2));
        assert!(astral.within_bounds());
    }

    #[test]
    fn the_wire_answer_of_a_bare_error_and_a_not_built_shim() {
        assert_eq!(
            PlaceResult::error("nope").to_json(),
            json!({ "status": "error", "error": "nope" })
        );
        assert_eq!(
            PlaceResult::not_built(ScanArch::X64).to_json(),
            json!({ "status": "shim-not-built", "arch": "x64" })
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_is_not_utf8_answers_an_error_not_a_lossy_path() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let bad = PathBuf::from(OsStr::from_bytes(b"/b/\xff.dll"));
        let result = PlaceResult {
            shim_path: Some(bad),
            ..PlaceResult::bare(PlaceStatus::Placed)
        };
        assert_eq!(result.to_json()["status"], "error");
    }

    #[cfg(unix)]
    /// A scan port answering one x86 importer with a covered symbol, for the placement tests below.
    struct X86Importer;

    #[cfg(unix)]
    impl crate::ports::PeScans for X86Importer {
        fn steam_api_imports(&self, _: &Path, _: &str) -> Result<Value, String> {
            Ok(json!({
                "status": "ok", "arch": "x86", "dll": "steam_api.dll", "symbols": ["SteamAPI_Init"]
            }))
        }
        fn pe_imported_dlls(&self, _: &Path) -> Result<Value, String> {
            Err("unscripted".to_string())
        }
        fn contained_real(&self, path: &Path, _: &Path) -> Result<Value, String> {
            Ok(json!({ "real": path, "reason": null }))
        }
        fn steam_drm(&self, _: &Path) -> Result<Value, String> {
            Ok(
                json!({ "parsed": true, "cegMarkers": [], "hasBindSection": false, "readError": null }),
            )
        }
        fn steamstub_section(&self, _: &Path) -> Result<Value, String> {
            Ok(json!({ "drmWrapper": "none", "readError": null }))
        }
    }

    #[cfg(unix)]
    struct NoStore;

    #[cfg(unix)]
    impl crate::ports::BridgeStore for NoStore {
        fn bridge_record(&self, _: &str) -> Option<Value> {
            None
        }
        fn replace_bridge_record(&self, _: &str, _: Option<Value>) -> Result<bool, String> {
            Err("read-only".to_string())
        }
    }

    /// A home with the bridge bottle of app 1000000, its game folder, an exe and the two built shims.
    #[cfg(unix)]
    fn placement_fixture() -> (tempfile::TempDir, BridgeCtx, PathBuf, PathBuf) {
        placement_fixture_with(std::sync::Arc::new(X86Importer))
    }

    /// [`placement_fixture`] with its own scan port.
    #[cfg(unix)]
    fn placement_fixture_with(
        scans: std::sync::Arc<dyn crate::ports::PeScans>,
    ) -> (tempfile::TempDir, BridgeCtx, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let home = fs::canonicalize(dir.path()).unwrap();
        let game = bottle_dir(&home, "GameLibSteamBridge-1000000")
            .join("drive_c")
            .join("Game");
        fs::create_dir_all(&game).unwrap();
        let exe = game.join("Game.exe");
        fs::write(&exe, b"MZ").unwrap();
        let built = home.join("built");
        fs::create_dir_all(&built).unwrap();
        fs::write(
            built.join("steam_api.dll"),
            b"MZ GameLibSteamBridgeShim/2 x86",
        )
        .unwrap();
        fs::write(
            built.join("steam_api64.dll"),
            b"MZ GameLibSteamBridgeShim/2 x64",
        )
        .unwrap();
        let ctx = BridgeCtx {
            store: std::sync::Arc::new(NoStore),
            paths: crate::ports::BridgePaths {
                user_home: home.clone(),
                built_shim86: built.join("steam_api.dll"),
                built_shim64: built.join("steam_api64.dll"),
            },
            scans,
            cm: std::sync::Arc::new(crate::ports::test_support::NoCm),
            shutdown: gamelib_core::shutdown::Shutdown::new(),
        };
        (dir, ctx, game, exe)
    }

    #[cfg(unix)]
    fn args_for(exe: &Path) -> PlaceArgs {
        PlaceArgs {
            app_id: "1000000".to_string(),
            game_exe_path: exe.to_string_lossy().into_owned(),
            bottle_name: None,
            persisted_interface_versions: None,
            persisted_original_fingerprints: None,
            game_install_root: None,
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_at_the_target_is_refused_and_nothing_outside_the_bottle_is_written() {
        let (dir, ctx, game, exe) = placement_fixture();
        let outside = dir.path().join("outside.dll");
        fs::write(&outside, b"someone else's file").unwrap();
        std::os::unix::fs::symlink(&outside, game.join("steam_api.dll")).unwrap();
        let result = place_shim(&ctx, &args_for(&exe));
        assert_eq!(result.status, PlaceStatus::Error, "{result:?}");
        assert_eq!(
            result.error.as_deref(),
            Some("Refused to place over a symbolic link: \"steam_api.dll\"")
        );
        assert_eq!(fs::read(&outside).unwrap(), b"someone else's file");
        assert!(!game.join("steam_api.dll.gamelib-orig").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_dangling_symlink_at_the_target_is_refused_too() {
        let (dir, ctx, game, exe) = placement_fixture();
        let outside = dir.path().join("not-yet.dll");
        std::os::unix::fs::symlink(&outside, game.join("steam_api.dll")).unwrap();
        let result = place_shim(&ctx, &args_for(&exe));
        assert_eq!(result.status, PlaceStatus::Error, "{result:?}");
        assert!(
            !outside.exists(),
            "the copy must not create the link's target"
        );
    }

    #[cfg(unix)]
    /// An importer scan that begins shutdown (as a quit mid-placement would) before it answers.
    struct QuitsDuringScan(gamelib_core::shutdown::Shutdown);

    #[cfg(unix)]
    impl crate::ports::PeScans for QuitsDuringScan {
        fn steam_api_imports(&self, exe: &Path, app_id: &str) -> Result<Value, String> {
            let _ = self.0.drain(std::time::Duration::ZERO);
            crate::ports::PeScans::steam_api_imports(&X86Importer, exe, app_id)
        }
        fn pe_imported_dlls(&self, exe: &Path) -> Result<Value, String> {
            crate::ports::PeScans::pe_imported_dlls(&X86Importer, exe)
        }
        fn contained_real(&self, path: &Path, root: &Path) -> Result<Value, String> {
            crate::ports::PeScans::contained_real(&X86Importer, path, root)
        }
        fn steam_drm(&self, exe: &Path) -> Result<Value, String> {
            crate::ports::PeScans::steam_drm(&X86Importer, exe)
        }
        fn steamstub_section(&self, exe: &Path) -> Result<Value, String> {
            crate::ports::PeScans::steamstub_section(&X86Importer, exe)
        }
    }

    /// G-95-2: quitting between the scan and the copy refuses the write, and leaves the game's own dll alone.
    #[cfg(unix)]
    #[test]
    fn a_placement_cancelled_before_its_write_writes_nothing() {
        let shutdown = gamelib_core::shutdown::Shutdown::new();
        let (_dir, mut ctx, game, exe) =
            placement_fixture_with(std::sync::Arc::new(QuitsDuringScan(shutdown.clone())));
        ctx.shutdown = shutdown;
        fs::write(game.join("steam_api.dll"), b"game original SteamUser023").unwrap();
        let result = place_shim(&ctx, &args_for(&exe));
        assert_eq!(result.status, PlaceStatus::Error, "{result:?}");
        assert_eq!(
            result.error.as_deref(),
            Some("GameLib is quitting: the shim was not placed")
        );
        assert_eq!(
            fs::read(game.join("steam_api.dll")).unwrap(),
            b"game original SteamUser023"
        );
        let leftovers: Vec<String> = fs::read_dir(&game)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".gamelib-orig") || n.contains(".gamelib-tmp"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    /// G-95-2: a placement that began after shutdown did (it waited on the lock across a quit) writes nothing.
    #[cfg(unix)]
    #[test]
    fn a_placement_that_starts_after_the_quit_writes_nothing() {
        let (_dir, ctx, game, exe) = placement_fixture();
        fs::write(game.join("steam_api.dll"), b"game original SteamUser023").unwrap();
        let _ = ctx.shutdown.drain(std::time::Duration::ZERO);
        let result = place_shim(&ctx, &args_for(&exe));
        assert_eq!(result.status, PlaceStatus::Error, "{result:?}");
        assert_eq!(
            fs::read(game.join("steam_api.dll")).unwrap(),
            b"game original SteamUser023"
        );
        assert!(!game.join("steam_api.dll.gamelib-orig").exists());
    }

    /// G-95-2: a cancel after the probe pass restores none of the targets.
    #[cfg(unix)]
    #[test]
    fn a_withhold_cancelled_before_its_restores_restores_nothing() {
        let (_dir, ctx, game, _exe) = placement_fixture();
        let bottle = bottle_dir(&ctx.paths.user_home, "GameLibSteamBridge-1000000");
        let (first, other) = (game.join("steam_api.dll"), game.join("steam_api64.dll"));
        let shim86 = b"MZ GameLibSteamBridgeShim/2 x86";
        let shim64 = b"MZ GameLibSteamBridgeShim/2 x64";
        fs::write(&first, shim86).unwrap();
        fs::write(&other, shim64).unwrap();
        fs::write(
            game.join("steam_api.dll.gamelib-orig"),
            b"MZ first original",
        )
        .unwrap();
        fs::write(
            game.join("steam_api64.dll.gamelib-orig"),
            b"MZ second original",
        )
        .unwrap();
        let _ = ctx.shutdown.drain(std::time::Duration::ZERO);
        let result = withhold(
            &ctx,
            withhold_over(&bottle, vec![first.clone(), other.clone()]),
        );
        assert_eq!(result.status, PlaceStatus::Error, "{result:?}");
        assert_eq!(
            result.error.as_deref(),
            Some("GameLib is quitting: the shim was not placed")
        );
        assert!(fs::read(&first).unwrap() == shim86);
        assert!(fs::read(&other).unwrap() == shim64);
    }

    #[cfg(unix)]
    #[test]
    fn a_withheld_restore_is_refused_over_a_symlink() {
        let (dir, ctx, game, _exe) = placement_fixture();
        let outside = dir.path().join("outside.dll");
        fs::write(&outside, b"someone else's file").unwrap();
        let target = game.join("steam_api.dll");
        std::os::unix::fs::symlink(&outside, &target).unwrap();
        fs::write(game.join("steam_api.dll.gamelib-orig"), b"game original").unwrap();
        let result = withhold(
            &ctx,
            WithholdInput {
                bottle_dir: &game,
                shim_targets: vec![target],
                arch: ScanArch::X86,
                required: Vec::new(),
                stubbed_interfaces: Vec::new(),
                all_missing: Vec::new(),
                unservable: Vec::new(),
                scanned_at: "t",
                original_fingerprints: None,
            },
        );
        assert_eq!(result.status, PlaceStatus::Error);
        assert_eq!(fs::read(&outside).unwrap(), b"someone else's file");
    }

    #[cfg(unix)]
    #[test]
    fn a_plain_placement_still_places_and_keeps_the_original() {
        let (_dir, ctx, game, exe) = placement_fixture();
        fs::write(game.join("steam_api.dll"), b"game original SteamUser023").unwrap();
        let result = place_shim(&ctx, &args_for(&exe));
        assert_eq!(result.status, PlaceStatus::Placed, "{result:?}");
        assert_eq!(
            fs::read(game.join("steam_api.dll")).unwrap(),
            b"MZ GameLibSteamBridgeShim/2 x86"
        );
        assert_eq!(
            fs::read(game.join("steam_api.dll.gamelib-orig")).unwrap(),
            b"game original SteamUser023"
        );
        // A second call with no persisted fingerprint rescans: the backup is one the persisted verdict never saw.
        let again = place_shim(&ctx, &args_for(&exe));
        assert_eq!(again.status, PlaceStatus::Placed);
    }

    /// CR-01: an interrupted placement leaves a truncated shim prefix at the target (no marker, so it reads as
    /// a game original). It must never replace the backup of the real original.
    #[cfg(unix)]
    #[test]
    fn a_truncated_shim_target_never_replaces_the_backup() {
        let (_dir, ctx, game, exe) = placement_fixture();
        let pe = crate::originals::synthetic_pe();
        let backup = game.join("steam_api.dll.gamelib-orig");
        fs::write(&backup, &pe).unwrap();
        fs::write(game.join("steam_api.dll"), b"MZ ").unwrap();
        let result = place_shim(&ctx, &args_for(&exe));
        assert_eq!(result.status, PlaceStatus::Placed, "{result:?}");
        assert!(
            fs::read(&backup).unwrap() == pe,
            "the backup still holds the original"
        );
        assert_eq!(
            fs::read(game.join("steam_api.dll")).unwrap(),
            b"MZ GameLibSteamBridgeShim/2 x86"
        );
    }

    /// CR-02: a directory link inside the bottle must not carry the shim or its backup out of it.
    #[cfg(unix)]
    #[test]
    fn a_directory_symlink_exe_parent_outside_the_bottle_is_refused() {
        let (dir, ctx, game, _exe) = placement_fixture();
        let outside = dir.path().join("outside-dir");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("Game.exe"), b"MZ").unwrap();
        fs::write(outside.join("steam_api.dll"), b"someone else's dll").unwrap();
        std::os::unix::fs::symlink(&outside, game.join("bin")).unwrap();
        let exe = game.join("bin").join("Game.exe");
        let result = place_shim(&ctx, &args_for(&exe));
        assert_eq!(result.status, PlaceStatus::Error, "{result:?}");
        let text = result.error.as_deref().unwrap_or_default();
        assert!(
            !text.contains(&*dir.path().to_string_lossy()),
            "the refusal names no path: {text}"
        );
        assert_eq!(
            fs::read(outside.join("steam_api.dll")).unwrap(),
            b"someone else's dll"
        );
        assert!(!outside.join("steam_api.dll.gamelib-orig").exists());
    }

    #[cfg(unix)]
    /// A scan port whose exe imports nothing from `steam_api(64).dll`: the install-root walk places.
    struct NoImports;

    #[cfg(unix)]
    impl crate::ports::PeScans for NoImports {
        fn steam_api_imports(&self, _: &Path, _: &str) -> Result<Value, String> {
            Ok(json!({ "status": "ok", "arch": null, "dll": null, "symbols": [] }))
        }
        fn pe_imported_dlls(&self, path: &Path) -> Result<Value, String> {
            X86Importer.pe_imported_dlls(path)
        }
        fn contained_real(&self, path: &Path, root: &Path) -> Result<Value, String> {
            X86Importer.contained_real(path, root)
        }
        fn steam_drm(&self, path: &Path) -> Result<Value, String> {
            X86Importer.steam_drm(path)
        }
        fn steamstub_section(&self, path: &Path) -> Result<Value, String> {
            X86Importer.steamstub_section(path)
        }
    }

    /// A game of the Portal shape when `exe_imports` is false: the launch exe imports nothing and `engine.dll` beside it
    /// imports `symbols`. When it is true the exe itself imports them.
    #[cfg(unix)]
    struct Importer {
        exe_imports: bool,
        symbols: Vec<&'static str>,
    }

    #[cfg(unix)]
    impl crate::ports::PeScans for Importer {
        fn steam_api_imports(&self, path: &Path, app_id: &str) -> Result<Value, String> {
            let is_exe = path.extension().is_some_and(|e| e == "exe");
            if is_exe != self.exe_imports {
                return NoImports.steam_api_imports(path, app_id);
            }
            Ok(json!({
                "status": "ok", "arch": "x86", "dll": "steam_api.dll", "symbols": self.symbols
            }))
        }
        fn pe_imported_dlls(&self, path: &Path) -> Result<Value, String> {
            X86Importer.pe_imported_dlls(path)
        }
        fn contained_real(&self, path: &Path, root: &Path) -> Result<Value, String> {
            X86Importer.contained_real(path, root)
        }
        fn steam_drm(&self, path: &Path) -> Result<Value, String> {
            X86Importer.steam_drm(path)
        }
        fn steamstub_section(&self, path: &Path) -> Result<Value, String> {
            X86Importer.steamstub_section(path)
        }
    }

    #[cfg(unix)]
    fn placed_with(exe_imports: bool, symbols: &[&'static str]) -> PlaceResult {
        let (_dir, ctx, game, exe) = placement_fixture_with(std::sync::Arc::new(Importer {
            exe_imports,
            symbols: symbols.to_vec(),
        }));
        fs::write(game.join("steam_api.dll"), b"MZ the game's own dll").unwrap();
        fs::write(game.join("engine.dll"), b"MZ").unwrap();
        place_shim(&ctx, &args_for(&exe))
    }

    /// Quick 261230-r7h: a function a file of the game imports is named apart from the other misses.
    #[cfg(unix)]
    #[test]
    fn a_missing_function_a_game_file_imports_is_recorded_as_a_missing_import() {
        for exe_imports in [true, false] {
            let result = placed_with(exe_imports, &["SteamAPI_Init", "SteamAPI_NotInTheShim"]);
            assert_eq!(result.status, PlaceStatus::PlacedMiss, "{exe_imports}");
            let verdict = result.verdict.expect("a verdict");
            assert_eq!(verdict.missing_imports, ["SteamAPI_NotInTheShim"]);
            assert_eq!(
                verdict.to_json()["missingImports"],
                json!(["SteamAPI_NotInTheShim"])
            );
        }
    }

    /// The marker of a dll nothing imports is a miss, and no import.
    #[cfg(unix)]
    #[test]
    fn a_miss_no_file_imports_records_no_missing_import() {
        let (_dir, ctx, game, exe) = placement_fixture_with(std::sync::Arc::new(NoImports));
        fs::write(game.join("steam_api.dll"), b"MZ the game's own dll").unwrap();
        let result = place_shim(&ctx, &args_for(&exe));
        assert_eq!(result.status, PlaceStatus::PlacedMiss);
        let verdict = result.verdict.expect("a verdict");
        assert_eq!(verdict.missing_symbols, ["steam_api.dll@runtime-loaded"]);
        assert!(verdict.missing_imports.is_empty());
        assert!(verdict.to_json().get("missingImports").is_none());
    }

    #[cfg(unix)]
    /// A scan port that parks every `steam_api_imports` call until a permit is released, and counts how many
    /// calls are inside it at once.
    struct ParkedScans {
        entries: std::sync::atomic::AtomicUsize,
        inside: std::sync::atomic::AtomicUsize,
        max_inside: std::sync::atomic::AtomicUsize,
        entered: std::sync::Mutex<std::sync::mpsc::Sender<()>>,
        permits: (std::sync::Mutex<usize>, std::sync::Condvar),
    }

    #[cfg(unix)]
    impl ParkedScans {
        fn new() -> (std::sync::Arc<Self>, std::sync::mpsc::Receiver<()>) {
            let (sender, receiver) = std::sync::mpsc::channel();
            let scans = std::sync::Arc::new(Self {
                entries: 0.into(),
                inside: 0.into(),
                max_inside: 0.into(),
                entered: std::sync::Mutex::new(sender),
                permits: (std::sync::Mutex::new(0), std::sync::Condvar::new()),
            });
            (scans, receiver)
        }

        fn release(&self, count: usize) {
            *self.permits.0.lock().unwrap() += count;
            self.permits.1.notify_all();
        }

        fn entries(&self) -> usize {
            self.entries.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    #[cfg(unix)]
    impl crate::ports::PeScans for ParkedScans {
        fn steam_api_imports(&self, path: &Path, app_id: &str) -> Result<Value, String> {
            use std::sync::atomic::Ordering::SeqCst;
            self.entries.fetch_add(1, SeqCst);
            let now = self.inside.fetch_add(1, SeqCst) + 1;
            self.max_inside.fetch_max(now, SeqCst);
            let _ = self.entered.lock().unwrap().send(());
            {
                let mut permits = self.permits.0.lock().unwrap();
                while *permits == 0 {
                    permits = self.permits.1.wait(permits).unwrap();
                }
                *permits -= 1;
            }
            self.inside.fetch_sub(1, SeqCst);
            X86Importer.steam_api_imports(path, app_id)
        }
        fn pe_imported_dlls(&self, path: &Path) -> Result<Value, String> {
            X86Importer.pe_imported_dlls(path)
        }
        fn contained_real(&self, path: &Path, root: &Path) -> Result<Value, String> {
            X86Importer.contained_real(path, root)
        }
        fn steam_drm(&self, path: &Path) -> Result<Value, String> {
            X86Importer.steam_drm(path)
        }
        fn steamstub_section(&self, path: &Path) -> Result<Value, String> {
            X86Importer.steamstub_section(path)
        }
    }

    #[cfg(unix)]
    const WAIT: std::time::Duration = std::time::Duration::from_secs(5);

    /// CR-01, the concurrent route: a second placement of one title waits for the first to finish.
    #[cfg(unix)]
    #[test]
    fn two_placements_of_one_title_never_interleave() {
        use std::sync::atomic::Ordering::SeqCst;
        let (scans, entered) = ParkedScans::new();
        let (_dir, ctx, game, exe) = placement_fixture_with(scans.clone());
        // A game original, so the first placement leaves a backup the second sees (and places again).
        fs::write(game.join("steam_api.dll"), b"game original SteamUser023").unwrap();
        let args = args_for(&exe);
        let (first, second, seen_while_parked) = std::thread::scope(|scope| {
            let a = scope.spawn(|| place_shim(&ctx, &args));
            entered
                .recv_timeout(WAIT)
                .expect("the first placement scans");
            let b = scope.spawn(|| place_shim(&ctx, &args));
            std::thread::sleep(std::time::Duration::from_millis(200));
            let seen = scans.entries();
            // Always release, so a failing run cannot hang the scope.
            scans.release(8);
            (a.join().unwrap(), b.join().unwrap(), seen)
        });
        assert_eq!(
            seen_while_parked, 1,
            "the second placement scanned while the first was parked"
        );
        assert_eq!(first.status, PlaceStatus::Placed, "{first:?}");
        assert_eq!(second.status, PlaceStatus::Placed, "{second:?}");
        assert_eq!(scans.entries(), 2);
        assert_eq!(scans.max_inside.load(SeqCst), 1);
    }

    /// The lock is per bottle, not global: two titles scan side by side.
    #[cfg(unix)]
    #[test]
    fn placements_of_two_titles_run_side_by_side() {
        let (scans, entered) = ParkedScans::new();
        let (_dir, ctx, _game, exe) = placement_fixture_with(scans.clone());
        let second_game = bottle_dir(&ctx.paths.user_home, "GameLibSteamBridge-1000001")
            .join("drive_c")
            .join("Game");
        fs::create_dir_all(&second_game).unwrap();
        let second_exe = second_game.join("Game.exe");
        fs::write(&second_exe, b"MZ").unwrap();
        let first_args = args_for(&exe);
        let mut second_args = args_for(&second_exe);
        second_args.app_id = "1000001".to_string();
        let (first, second, both_in) = std::thread::scope(|scope| {
            let a = scope.spawn(|| place_shim(&ctx, &first_args));
            entered.recv_timeout(WAIT).expect("the first title scans");
            let b = scope.spawn(|| place_shim(&ctx, &second_args));
            let both_in = entered
                .recv_timeout(std::time::Duration::from_secs(2))
                .is_ok();
            scans.release(8);
            (a.join().unwrap(), b.join().unwrap(), both_in)
        });
        assert!(both_in, "the second title waited on the first title's lock");
        assert_eq!(scans.entries(), 2);
        assert_eq!(first.status, PlaceStatus::Placed, "{first:?}");
        assert_eq!(second.status, PlaceStatus::Placed, "{second:?}");
    }

    #[cfg(unix)]
    /// The inputs of a withhold over `targets`, every other field empty.
    fn withhold_over<'a>(bottle: &'a Path, targets: Vec<PathBuf>) -> WithholdInput<'a> {
        WithholdInput {
            bottle_dir: bottle,
            shim_targets: targets,
            arch: ScanArch::X86,
            required: Vec::new(),
            stubbed_interfaces: Vec::new(),
            all_missing: Vec::new(),
            unservable: Vec::new(),
            scanned_at: "t",
            original_fingerprints: None,
        }
    }

    /// WR-05: two placed shims, the first with a restorable backup. `second` sets up the second.
    #[cfg(unix)]
    fn withhold_with_a_bad_second_target(second: impl Fn(&Path, &Path)) {
        let (dir, ctx, game, _exe) = placement_fixture();
        let bottle = bottle_dir(&ctx.paths.user_home, "GameLibSteamBridge-1000000");
        let (first, other) = (game.join("steam_api.dll"), game.join("steam_api64.dll"));
        let shim = b"MZ GameLibSteamBridgeShim/2 x86";
        fs::write(&first, shim).unwrap();
        fs::write(
            game.join("steam_api.dll.gamelib-orig"),
            b"MZ the first original",
        )
        .unwrap();
        second(dir.path(), &other);
        let result = withhold(&ctx, withhold_over(&bottle, vec![first.clone(), other]));
        assert_eq!(result.status, PlaceStatus::Error, "{result:?}");
        assert!(
            fs::read(&first).unwrap() == shim,
            "the first target was restored before the second failed"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_withhold_that_cannot_restore_every_target_restores_none() {
        withhold_with_a_bad_second_target(|_, other| {
            // A GameLib shim with no backup at all.
            fs::write(other, b"MZ GameLibSteamBridgeShim/2 x64").unwrap();
        });
    }

    #[cfg(unix)]
    #[test]
    fn a_withhold_with_a_symlinked_second_target_restores_none() {
        withhold_with_a_bad_second_target(|root, other| {
            let outside = root.join("outside.dll");
            fs::write(&outside, b"someone else's file").unwrap();
            std::os::unix::fs::symlink(&outside, other).unwrap();
        });
    }

    /// CR-02 on the runtime-loaded branch: the exe's folder is a link out of the bottle, and the walk starts
    /// at the exe's folder, so it finds the dll there. Nothing may be written outside.
    #[cfg(unix)]
    #[test]
    fn a_runtime_loaded_dll_under_a_directory_symlink_out_of_the_bottle_is_refused() {
        let (dir, ctx, game, _exe) = placement_fixture_with(std::sync::Arc::new(NoImports));
        let outside = dir.path().join("outside-dir");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("Game.exe"), b"MZ").unwrap();
        fs::write(outside.join("steam_api.dll"), b"MZ game original").unwrap();
        std::os::unix::fs::symlink(&outside, game.join("bin")).unwrap();
        let exe = game.join("bin").join("Game.exe");
        let result = place_shim(&ctx, &args_for(&exe));
        assert_eq!(result.status, PlaceStatus::Error, "{result:?}");
        assert_eq!(
            result.error.as_deref(),
            Some("Runtime-loaded dll path is outside the bridge bottle")
        );
        assert_eq!(
            fs::read(outside.join("steam_api.dll")).unwrap(),
            b"MZ game original"
        );
        assert!(!outside.join("steam_api.dll.gamelib-orig").exists());
    }

    /// The two game-original dlls of a runtime-loaded batch, seeded in `game`.
    #[cfg(unix)]
    fn two_originals(game: &Path) -> Vec<RuntimeSteamApiDll> {
        ["steam_api.dll", "steam_api64.dll"]
            .into_iter()
            .map(|name| {
                let path = game.join(name);
                fs::write(&path, b"MZ game original").unwrap();
                RuntimeSteamApiDll {
                    name: name.to_string(),
                    path,
                    is_gamelib_shim: false,
                }
            })
            .collect()
    }

    /// 95 IN-04: a quit that arrives after the first dll of a runtime-loaded batch was placed lets the batch finish,
    /// so the game is never left with one dll placed and the other not.
    #[cfg(unix)]
    #[test]
    fn a_quit_inside_a_runtime_loaded_batch_lets_it_finish() {
        let (_dir, ctx, game, _exe) = placement_fixture();
        let bottle = bottle_dir(&ctx.paths.user_home, "GameLibSteamBridge-1000000");
        let dlls = two_originals(&game);
        let mut reached = 0;
        let quits_at_the_second = dlls.iter().inspect(|_| {
            reached += 1;
            if reached == 2 {
                let _ = ctx.shutdown.drain(std::time::Duration::ZERO);
            }
        });
        let refused = copy_over_runtime_loaded(&ctx, &bottle, quits_at_the_second);
        assert_eq!(refused, None);
        assert!(ctx.shutdown.token().is_cancelled());
        for dll in &dlls {
            assert!(is_gamelib_shim_file(&dll.path).unwrap(), "{}", dll.name);
            assert_eq!(
                fs::read(backup_path_for(&dll.path)).unwrap(),
                b"MZ game original"
            );
        }
    }

    #[cfg(unix)]
    /// [`NoImports`], but its importer scan begins shutdown before it answers.
    struct QuitsDuringNoImportScan(gamelib_core::shutdown::Shutdown);

    #[cfg(unix)]
    impl crate::ports::PeScans for QuitsDuringNoImportScan {
        fn steam_api_imports(&self, exe: &Path, app_id: &str) -> Result<Value, String> {
            let _ = self.0.drain(std::time::Duration::ZERO);
            crate::ports::PeScans::steam_api_imports(&NoImports, exe, app_id)
        }
        fn pe_imported_dlls(&self, exe: &Path) -> Result<Value, String> {
            crate::ports::PeScans::pe_imported_dlls(&NoImports, exe)
        }
        fn contained_real(&self, path: &Path, root: &Path) -> Result<Value, String> {
            crate::ports::PeScans::contained_real(&NoImports, path, root)
        }
        fn steam_drm(&self, exe: &Path) -> Result<Value, String> {
            crate::ports::PeScans::steam_drm(&NoImports, exe)
        }
        fn steamstub_section(&self, exe: &Path) -> Result<Value, String> {
            crate::ports::PeScans::steamstub_section(&NoImports, exe)
        }
    }

    /// 95 IN-04: a quit that arrives before the runtime-loaded batch starts refuses it whole.
    #[cfg(unix)]
    #[test]
    fn a_quit_before_a_runtime_loaded_batch_writes_nothing() {
        let shutdown = gamelib_core::shutdown::Shutdown::new();
        let (_dir, mut ctx, game, exe) = placement_fixture_with(std::sync::Arc::new(
            QuitsDuringNoImportScan(shutdown.clone()),
        ));
        ctx.shutdown = shutdown;
        let dlls = two_originals(&game);
        let result = place_shim(&ctx, &args_for(&exe));
        assert_eq!(result.status, PlaceStatus::Error, "{result:?}");
        assert_eq!(
            result.error.as_deref(),
            Some("GameLib is quitting: the shim was not placed")
        );
        for dll in &dlls {
            assert_eq!(fs::read(&dll.path).unwrap(), b"MZ game original");
            assert!(!backup_path_for(&dll.path).exists(), "{}", dll.name);
        }
    }

    #[cfg(unix)]
    /// An importer scan that answers its own error with a given text.
    struct ScanSays(&'static str);

    #[cfg(unix)]
    impl crate::ports::PeScans for ScanSays {
        fn steam_api_imports(&self, _: &Path, _: &str) -> Result<Value, String> {
            Ok(json!({ "status": "error", "error": self.0 }))
        }
        fn pe_imported_dlls(&self, exe: &Path) -> Result<Value, String> {
            crate::ports::PeScans::pe_imported_dlls(&X86Importer, exe)
        }
        fn contained_real(&self, path: &Path, root: &Path) -> Result<Value, String> {
            crate::ports::PeScans::contained_real(&X86Importer, path, root)
        }
        fn steam_drm(&self, exe: &Path) -> Result<Value, String> {
            crate::ports::PeScans::steam_drm(&X86Importer, exe)
        }
        fn steamstub_section(&self, exe: &Path) -> Result<Value, String> {
            crate::ports::PeScans::steamstub_section(&X86Importer, exe)
        }
    }

    /// 95 IN-03: no error text holds what placement was given: not the raw appId, the bottle name, the exe path or
    /// a dll path, the texts passed on from the import scan included.
    #[cfg(unix)]
    #[test]
    fn no_placement_error_text_names_a_path_a_bottle_or_an_id() {
        let (_dir, ctx, _game, exe) = placement_fixture();
        let bottle = bottle_dir(&ctx.paths.user_home, "GameLibSteamBridge-1000000");
        let mut errors = Vec::new();

        let mut args = args_for(&exe);
        args.app_id = "PLANTED-APPID".to_string();
        errors.push(place_shim(&ctx, &args).error);
        let mut args = args_for(&exe);
        args.bottle_name = Some("../PLANTED-BOTTLE".to_string());
        errors.push(place_shim(&ctx, &args).error);
        errors.push(place_shim(&ctx, &args_for(Path::new("/PLANTED-EXE/Game.exe"))).error);
        let outside = RuntimeSteamApiDll {
            name: "steam_api.dll".to_string(),
            path: PathBuf::from("/PLANTED-DLL/steam_api.dll"),
            is_gamelib_shim: false,
        };
        errors.push(copy_over_runtime_loaded(&ctx, &bottle, [&outside]).and_then(|r| r.error));

        for scan_text in [
            r#"could not read "/PLANTED-SCAN/Game.exe": permission denied"#,
            r#"not a parseable PE: "/PLANTED-SCAN/Game.exe""#,
            "refused /PLANTED-SCAN/Game.exe",
            r"refused C:\PLANTED-SCAN\Game.exe",
            r#"refused "PLANTED-SCAN""#,
            "both steam_api headings present",
        ] {
            let (_dir, ctx, _game, exe) =
                placement_fixture_with(std::sync::Arc::new(ScanSays(scan_text)));
            errors.push(place_shim(&ctx, &args_for(&exe)).error);
        }

        let errors: Vec<String> = errors.into_iter().map(Option::unwrap_or_default).collect();
        let leaks: Vec<&String> = errors.iter().filter(|e| e.contains("PLANTED")).collect();
        assert!(leaks.is_empty(), "{leaks:#?}");
        assert_eq!(
            errors,
            [
                "Invalid appId",
                "Invalid bottle name",
                "Game exe path is outside the bridge bottle",
                "Runtime-loaded dll path is outside the bridge bottle",
                "The game exe could not be read",
                "The game exe is not a parseable PE",
                "Rust scan failed",
                "Rust scan failed",
                "Rust scan failed",
                "both steam_api headings present",
            ]
        );
    }

    #[test]
    fn the_errno_words_are_nodes() {
        assert_eq!(errno_word(io::ErrorKind::IsADirectory), "EISDIR");
        assert_eq!(errno_word(io::ErrorKind::NotFound), "ENOENT");
        assert_eq!(errno_word(io::ErrorKind::Other), "EIO");
        assert_eq!(
            refusal_text(BackupRefusal::BackupNotRegular),
            "Error: backup path exists and is not a regular file"
        );
        assert_eq!(
            refusal_text(BackupRefusal::Unreadable(io::ErrorKind::IsADirectory)),
            "Error: <EISDIR>"
        );
    }
}
