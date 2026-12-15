//! The install-tree walks of the Steam bridge (95-08), ported from `bridgeScan.ts`: bottle containment,
//! the walk root, the runtime-loaded `steam_api(64).dll` walk, the Unreal stub-plus-Shipping layout, the
//! importer-PE walk, the Mono managed scan with its per-arch family partition, and the AnyCPU-aware arch
//! read. Replayed against the `walk` goldens (`tests/golden_walk.rs`).
//!
//! The invariants of the walks, kept verbatim from the TypeScript: depth 4; a 512-file importer cap and a
//! 256-assembly managed cap; symlinks skipped (by entry type and an `lstat` re-check); `.exe`/`.dll` only;
//! exact-name `steam_api` exclusion; a `.gamelib-orig` backup is never a candidate; Shipping exes scanned
//! first and outside the file cap; containment inside the bottle.
//!
//! Containment is lexical resolve-and-relative, never a text prefix (a sibling bottle `...-10000000` is
//! not inside `...-1000000`, `..` does not escape by being spelled as text, and a child named `..foo` is
//! still contained). It is deliberately not a real-path check: a symlink inside the bottle reads as
//! contained, and it is the walks that refuse to follow one.
//!
//! A directory is walked in name order, so what the walk finds and the order it scans in never depend on
//! the filesystem's own order (the TypeScript's result order did). Nothing here spawns, removes a tree or
//! writes: the walks only read. The PE scans go through the [`PeScans`](crate::ports::PeScans) port and the
//! readers of `gamelib-scan`, in process.
//!
//! Secret hygiene (T-28-04): nothing here logs. A cap warning is returned to the caller as a
//! [`WalkWarning`], whose [`WalkWarning::message`] is the TypeScript's text (it names a path, for the
//! goldens) and whose [`WalkWarning::reason`] is the fixed word a log line may carry.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use gamelib_scan::interface_versions::{read_managed_interface_version_strings, DEFAULT_MAX_BYTES};
use gamelib_scan::managed::{read_managed_steam_api_imports, read_pe_effective_arch, Arch};
use gamelib_scan::reader::FileReader;

use crate::originals::is_gamelib_shim_file;
use crate::ports::PeScans;
use crate::shim_tables::{SHIM64_SERVED, SHIM86_SERVED};
use crate::verdict::ScanArch;

/// `RUNTIME_WALK_MAX_DEPTH`: how many folders below the root a walk descends.
pub const RUNTIME_WALK_MAX_DEPTH: usize = 4;
/// `IMPORTER_SCAN_MAX_FILES`: the most PEs the importer walk scans (T-i94-02).
pub const IMPORTER_SCAN_MAX_FILES: usize = 512;
/// `MANAGED_MAX_FILES`: the most assemblies the managed scan reads (T-53-18).
pub const MANAGED_MAX_FILES: usize = 256;
/// `UE_SHIPPING_MAX`: the most Unreal Shipping exes one layout reports.
pub const UE_SHIPPING_MAX: usize = 8;

/// The interface-version read cap for a managed assembly (`DEFAULT_MAX_BYTES` of the TypeScript).
const MANAGED_VERSION_READ_MAX: u64 = DEFAULT_MAX_BYTES;

/// A cap a walk hit. The caller's sink decides what to do with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WalkWarning {
    /// The importer-PE walk stopped at [`IMPORTER_SCAN_MAX_FILES`] for this label (an app id).
    ImporterCap { label: String },
    /// The managed scan stopped at [`MANAGED_MAX_FILES`] in this folder.
    ManagedCap { managed_dir: PathBuf },
}

impl WalkWarning {
    /// The TypeScript's one-line text. [`WalkWarning::ManagedCap`] names a path: use it for a recording or
    /// a user-visible report, never for a log line ([`WalkWarning::reason`]).
    pub fn message(&self) -> String {
        match self {
            WalkWarning::ImporterCap { label } => format!(
                "placeShimForGame: importer-PE scan hit the {IMPORTER_SCAN_MAX_FILES}-file cap for appId {label} -- remaining files not scanned"
            ),
            WalkWarning::ManagedCap { managed_dir } => format!(
                "managed scan hit the {MANAGED_MAX_FILES}-file cap in \"{}\" -- remaining assemblies not scanned",
                managed_dir.display()
            ),
        }
    }

    /// A fixed word naming the cap, safe for a log line (no path, no id).
    pub fn reason(&self) -> &'static str {
        match self {
            WalkWarning::ImporterCap { .. } => "importer-pe-cap",
            WalkWarning::ManagedCap { .. } => "managed-cap",
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Containment
// ---------------------------------------------------------------------------------------------

/// Node's `path.resolve` for an absolute path, without the filesystem: `.` dropped, `..` popping a
/// segment (and never past the root). Every caller passes absolute paths; a relative one is normalised in
/// place, never joined to the working directory.
pub fn lexical_resolve(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => out.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::Prefix(_) | Component::RootDir) => {}
                _ => out.push(".."),
            },
            Component::Normal(name) => out.push(name),
        }
    }
    out
}

/// `isContainedWithin`: true iff `candidate` resolves to a place strictly inside `root`. Both are
/// resolved lexically and compared segment by segment: an empty remainder (the root itself) or any
/// segment of the root left over (the candidate is above or beside it) is not contained. A text prefix
/// is never the test.
pub fn is_contained_within(root: &Path, candidate: &Path) -> bool {
    let root = lexical_resolve(root);
    let candidate = lexical_resolve(candidate);
    let mut root_parts = root.components();
    let mut candidate_parts = candidate.components();
    loop {
        match (root_parts.next(), candidate_parts.next()) {
            (Some(a), Some(b)) if a == b => continue,
            (None, Some(_)) => return true,
            _ => return false,
        }
    }
}

/// `resolveWalkRoot`: the bottle-contained root both placement branches walk. The game install root when
/// it is set (not empty) and inside the bottle; the exe's own folder otherwise (T-oq7-03, T-24-06).
pub fn resolve_walk_root(
    bottle_dir: &Path,
    resolved_exe_path: &Path,
    game_install_root: Option<&Path>,
) -> PathBuf {
    if let Some(root) = game_install_root {
        if !root.as_os_str().is_empty() {
            let resolved = lexical_resolve(root);
            if is_contained_within(bottle_dir, &resolved) {
                return resolved;
            }
        }
    }
    resolved_exe_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| resolved_exe_path.to_path_buf())
}

// ---------------------------------------------------------------------------------------------
// Directory reads
// ---------------------------------------------------------------------------------------------

/// One directory entry: its name and what it is, never following a link.
struct Entry {
    name: String,
    path: PathBuf,
    is_symlink: bool,
    is_dir: bool,
    is_file: bool,
}

/// The entries of `dir` in name order; `None` when it cannot be read. A name is compared as bytes (the
/// TypeScript's default sort), so the order is the same on every filesystem.
fn read_dir_sorted(dir: &Path) -> Option<Vec<Entry>> {
    let mut entries: Vec<Entry> = fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let kind = entry.file_type().ok()?;
            Some(Entry {
                name: entry.file_name().to_string_lossy().into_owned(),
                path: entry.path(),
                is_symlink: kind.is_symlink(),
                is_dir: kind.is_dir(),
                is_file: kind.is_file(),
            })
        })
        .collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Some(entries)
}

/// `isRealDir`: a directory that is not a link, by `lstat`.
fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.is_dir() && !m.file_type().is_symlink())
        .unwrap_or(false)
}

/// An `lstat` that says the path is a symlink, or cannot be taken: the walks skip both.
fn is_link_or_unreadable(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(true)
}

/// A path as text for ordering and equality of recorded lists (the TypeScript sorts path strings).
fn text_of(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

// ---------------------------------------------------------------------------------------------
// The runtime-loaded steam_api walk
// ---------------------------------------------------------------------------------------------

/// A `steam_api.dll` or `steam_api64.dll` found in the install tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeSteamApiDll {
    /// The lowercased file name: `steam_api.dll` or `steam_api64.dll`.
    pub name: String,
    pub path: PathBuf,
    /// The file at `path` is already a GameLib shim (quick 261023-oq7).
    pub is_gamelib_shim: bool,
}

/// `findRuntimeLoadedSteamApiDlls` (CR-04, T-51-45): a bounded walk of the game's install tree for
/// `steam_api(64).dll`: the game's own and, since the shim is placed over a runtime-loaded dll, GameLib
/// shims (flagged). `extra_roots` (the Unreal Steamworks folder) get the same walk and the result is
/// de-duplicated by resolved path. Depth-limited, exact names only (a `<dll>.gamelib-orig` never
/// matches), never following a symlink.
pub fn find_runtime_loaded_steam_api_dlls(
    root: &Path,
    extra_roots: &[PathBuf],
) -> Vec<RuntimeSteamApiDll> {
    fn walk(dir: &Path, depth: usize, found: &mut Vec<RuntimeSteamApiDll>) {
        let Some(entries) = read_dir_sorted(dir) else {
            return;
        };
        for entry in entries {
            if entry.is_symlink {
                continue;
            }
            if entry.is_dir {
                if depth < RUNTIME_WALK_MAX_DEPTH {
                    walk(&entry.path, depth + 1, found);
                }
                continue;
            }
            if !entry.is_file {
                continue;
            }
            let lower = entry.name.to_lowercase();
            // Exact names only: `<dll>.gamelib-orig` backups never match (j4l).
            if lower != "steam_api.dll" && lower != "steam_api64.dll" {
                continue;
            }
            if is_link_or_unreadable(&entry.path) {
                continue;
            }
            let Ok(is_shim) = is_gamelib_shim_file(&entry.path) else {
                continue;
            };
            found.push(RuntimeSteamApiDll {
                name: lower,
                path: entry.path,
                is_gamelib_shim: is_shim,
            });
        }
    }

    let mut found = Vec::new();
    walk(root, 0, &mut found);
    // quick 261024-ir1: extra roots get the same bounded walk; they overlap the main walk, so the
    // result is de-duplicated by resolved path, first seen wins.
    for extra in extra_roots {
        walk(extra, 0, &mut found);
    }
    let mut seen = BTreeSet::new();
    found.retain(|d| seen.insert(lexical_resolve(&d.path)));
    found
}

// ---------------------------------------------------------------------------------------------
// The Unreal layout
// ---------------------------------------------------------------------------------------------

/// What [`find_unreal_layout`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnrealLayout {
    /// `Engine/Binaries/ThirdParty/Steamworks`, when every segment is a real folder inside the bottle.
    pub steamworks_dir: Option<PathBuf>,
    /// The `*-Win64-Shipping.exe` files, sorted by path, at most [`UE_SHIPPING_MAX`].
    pub shipping_exes: Vec<PathBuf>,
}

/// `findUnrealLayout` (quick 261024-ir1, T-ir1-01..03): the Unreal Engine 4/5 layout probe. The launch
/// stub imports nothing from `steam_api`; the real importer is `<P>/Binaries/Win64/<P>-Win64-Shipping.exe`
/// and the dll sits under `Engine/Binaries/ThirdParty/Steamworks`, past the walk's depth. `None` unless a
/// real `Engine/` folder sits beside the stub. Every segment is `lstat`-checked and contained in the
/// bottle.
pub fn find_unreal_layout(bottle_dir: &Path, ue_root: &Path) -> Option<UnrealLayout> {
    if !is_real_dir(&ue_root.join("Engine")) {
        return None;
    }

    let steamworks = ue_root
        .join("Engine")
        .join("Binaries")
        .join("ThirdParty")
        .join("Steamworks");
    let segments = [
        ue_root.join("Engine").join("Binaries"),
        ue_root.join("Engine").join("Binaries").join("ThirdParty"),
        steamworks.clone(),
    ];
    let mut steamworks_dir = segments
        .iter()
        .all(|segment| is_real_dir(segment))
        .then_some(steamworks);
    if let Some(dir) = &steamworks_dir {
        if !is_contained_within(bottle_dir, &lexical_resolve(dir)) {
            steamworks_dir = None;
        }
    }

    let mut shipping_exes: Vec<PathBuf> = Vec::new();
    let Some(top) = read_dir_sorted(ue_root) else {
        return Some(UnrealLayout {
            steamworks_dir,
            shipping_exes,
        });
    };
    for entry in top {
        if entry.is_symlink || !entry.is_dir {
            continue;
        }
        if entry.name.to_lowercase() == "engine" {
            continue;
        }
        let win64 = entry.path.join("Binaries").join("Win64");
        if !is_real_dir(&entry.path)
            || !is_real_dir(&entry.path.join("Binaries"))
            || !is_real_dir(&win64)
        {
            continue;
        }
        let Some(files) = read_dir_sorted(&win64) else {
            continue;
        };
        for file in files {
            if file.is_symlink || !file.is_file {
                continue;
            }
            if !file.name.to_lowercase().ends_with("-shipping.exe") {
                continue;
            }
            if is_link_or_unreadable(&file.path) {
                continue;
            }
            if !is_contained_within(bottle_dir, &lexical_resolve(&file.path)) {
                continue;
            }
            shipping_exes.push(file.path);
        }
    }
    shipping_exes.sort_by_key(|p| text_of(p));
    shipping_exes.truncate(UE_SHIPPING_MAX);
    Some(UnrealLayout {
        steamworks_dir,
        shipping_exes,
    })
}

// ---------------------------------------------------------------------------------------------
// The importer-PE walk
// ---------------------------------------------------------------------------------------------

/// A PE other than the launch exe that imports `steam_api(64).dll`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SteamApiImporterPe {
    pub path: PathBuf,
    pub arch: ScanArch,
    pub symbols: Vec<String>,
    /// quick 261024-j4l: the subset read from the PE delay import table.
    pub delay_symbols: Vec<String>,
}

/// One scan reply as an importer, or `None` for an error, a PE that imports nothing, or a reply of a shape
/// this walk does not know (the TypeScript skipped a scan error and an arch of `none`).
fn importer_from_reply(path: &Path, reply: &serde_json::Value) -> Option<SteamApiImporterPe> {
    if reply["status"].as_str() != Some("ok") {
        return None;
    }
    let arch = match reply["arch"].as_str() {
        Some("x86") => ScanArch::X86,
        Some("x64") => ScanArch::X64,
        _ => return None,
    };
    let strings = |key: &str| -> Vec<String> {
        reply[key]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|s| s.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    Some(SteamApiImporterPe {
        path: path.to_path_buf(),
        arch,
        symbols: strings("symbols"),
        delay_symbols: strings("delaySymbols"),
    })
}

/// `findSteamApiImporterPes` (quick 261024-i94): a bounded walk of the install tree for PEs other than
/// the launch exe that import `steam_api(64).dll` (Grim Dawn's `x64/Engine.dll`). `priority_paths` (the
/// Unreal Shipping exes) are scanned first, outside the file cap, and never again by the walk. Candidates
/// are `.exe`/`.dll` files only; `steam_api*.dll` themselves and `exclude_path` are never scanned. Scans
/// run one after another through `ctx.scans`; a scan error skips that file. Only the `PeScans` port is needed, so a front end with no bridge context (the CLI) can run the walk. The 512th file past the cap
/// is the one that raises [`WalkWarning::ImporterCap`], once.
pub fn find_steam_api_importer_pes(
    scans: &dyn PeScans,
    label: &str,
    root: &Path,
    exclude_path: &Path,
    priority_paths: &[PathBuf],
    warn: &mut dyn FnMut(WalkWarning),
) -> Vec<SteamApiImporterPe> {
    struct State<'a> {
        scans: &'a dyn PeScans,
        label: &'a str,
        exclude: PathBuf,
        seen: BTreeSet<PathBuf>,
        found: Vec<SteamApiImporterPe>,
        scanned: usize,
        capped: bool,
        warn: &'a mut dyn FnMut(WalkWarning),
    }

    fn scan(state: &mut State<'_>, path: &Path) {
        if let Ok(reply) = state.scans.steam_api_imports(path, state.label) {
            if let Some(found) = importer_from_reply(path, &reply) {
                state.found.push(found);
            }
        }
    }

    fn walk(state: &mut State<'_>, dir: &Path, depth: usize) {
        let Some(entries) = read_dir_sorted(dir) else {
            return;
        };
        for entry in entries {
            if state.capped {
                return;
            }
            if entry.is_symlink {
                continue;
            }
            if entry.is_dir {
                if depth < RUNTIME_WALK_MAX_DEPTH {
                    walk(state, &entry.path, depth + 1);
                }
                continue;
            }
            if !entry.is_file {
                continue;
            }
            let lower = entry.name.to_lowercase();
            // `.exe`/`.dll` only: a `.gamelib-orig` backup is never a candidate (j4l).
            if !(lower.ends_with(".exe") || lower.ends_with(".dll")) {
                continue;
            }
            if lower == "steam_api.dll" || lower == "steam_api64.dll" {
                continue;
            }
            let resolved = lexical_resolve(&entry.path);
            if resolved == state.exclude || state.seen.contains(&resolved) {
                continue;
            }
            if is_link_or_unreadable(&entry.path) {
                continue;
            }
            if state.scanned >= IMPORTER_SCAN_MAX_FILES {
                state.capped = true;
                (state.warn)(WalkWarning::ImporterCap {
                    label: state.label.to_string(),
                });
                return;
            }
            state.scanned += 1;
            scan(state, &entry.path);
        }
    }

    let mut state = State {
        scans,
        label,
        exclude: lexical_resolve(exclude_path),
        seen: BTreeSet::new(),
        found: Vec::new(),
        scanned: 0,
        capped: false,
        warn,
    };
    // quick 261024-ir1: priority paths are scanned first, outside the cap, and never again by the walk.
    for path in priority_paths {
        let key = lexical_resolve(path);
        state.seen.insert(key.clone());
        if key == state.exclude {
            continue;
        }
        if is_link_or_unreadable(path) {
            continue;
        }
        scan(&mut state, path);
    }
    walk(&mut state, root, 0);
    state.found
}

// ---------------------------------------------------------------------------------------------
// The effective arch
// ---------------------------------------------------------------------------------------------

fn scan_arch(arch: Arch) -> ScanArch {
    match arch {
        Arch::X86 => ScanArch::X86,
        Arch::X64 => ScanArch::X64,
    }
}

/// `readFileEffectiveArch` (D-53-10 amended): the arch a PE actually launches as. An AnyCPU assembly
/// without 32BITREQUIRED/32BITPREFERRED is x64. Ranged reads; `None` on any error or a non-PE.
pub fn read_file_effective_arch(path: &Path) -> Option<ScanArch> {
    let mut reader = FileReader::open(path).ok()?;
    read_pe_effective_arch(&mut reader).map(scan_arch)
}

// ---------------------------------------------------------------------------------------------
// The managed (Mono) scan
// ---------------------------------------------------------------------------------------------

/// What [`scan_managed_steam_api`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManagedScanResult {
    Mono {
        /// Managed assemblies read.
        assemblies: usize,
        /// Files that did not parse as a PE / CLI image (or failed to read).
        unparsed: usize,
        /// The `steam_api` entry points the assemblies import for the scanned arch, sorted.
        symbols: Vec<String>,
        /// UTF-16 interface-version constants found in the assemblies, sorted.
        version_strings: Vec<String>,
    },
    /// An IL2CPP title (`GameAssembly.dll` beside the exe, no `Managed` folder): flagged, not parsed.
    Il2cpp,
    None,
}

/// `IL2CPP`'s recorded reason word.
pub const IL2CPP_REASON: &str = "il2cpp: not scanned";

/// `scanManagedSteamApi` (D-53-04 amended): scans `<exe dir>/<exe stem>_Data/Managed/*.dll` for
/// `steam_api` DllImports and UTF-16 interface-version constants (T-53-18/19: a real folder by `lstat`,
/// symlinks skipped, bottle containment, [`MANAGED_MAX_FILES`], ranged reads only). A title with
/// `GameAssembly.dll` beside the exe and no `Managed` folder is flagged, not parsed (no second parser).
pub fn scan_managed_steam_api(
    exe_path: &Path,
    bottle_dir: &Path,
    arch: ScanArch,
    warn: &mut dyn FnMut(WalkWarning),
) -> ManagedScanResult {
    let exe_dir = exe_path.parent().unwrap_or_else(|| Path::new(""));
    let file_name = exe_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = match file_name.len().checked_sub(4) {
        Some(at)
            if file_name.is_char_boundary(at) && file_name[at..].eq_ignore_ascii_case(".exe") =>
        {
            file_name[..at].to_string()
        }
        _ => file_name,
    };
    let managed_dir = exe_dir.join(format!("{stem}_Data")).join("Managed");
    let has_managed = is_real_dir(&managed_dir)
        && is_contained_within(bottle_dir, &lexical_resolve(&managed_dir));
    if !has_managed {
        if let Ok(meta) = fs::symlink_metadata(exe_dir.join("GameAssembly.dll")) {
            if meta.is_file() && !meta.file_type().is_symlink() {
                return ManagedScanResult::Il2cpp;
            }
        }
        return ManagedScanResult::None;
    }

    let Some(entries) = read_dir_sorted(&managed_dir) else {
        return ManagedScanResult::None;
    };
    let mut symbols = BTreeSet::new();
    let mut versions = BTreeSet::new();
    let mut assemblies = 0;
    let mut unparsed = 0;
    let dlls = entries
        .into_iter()
        .filter(|e| !e.is_symlink && e.is_file && e.name.to_lowercase().ends_with(".dll"));
    for (seen, entry) in dlls.enumerate() {
        if seen >= MANAGED_MAX_FILES {
            warn(WalkWarning::ManagedCap {
                managed_dir: managed_dir.clone(),
            });
            break;
        }
        if is_link_or_unreadable(&entry.path) {
            continue;
        }
        let Ok(mut reader) = FileReader::open(&entry.path) else {
            unparsed += 1;
            continue;
        };
        let imports = read_managed_steam_api_imports(&mut reader);
        if !imports.parsed {
            unparsed += 1;
            continue;
        }
        if !imports.is_managed {
            continue;
        }
        assemblies += 1;
        let names = match arch {
            ScanArch::X64 => &imports.steam_api_imports.steam_api64,
            ScanArch::X86 => &imports.steam_api_imports.steam_api,
        };
        symbols.extend(names.iter().cloned());
        versions.extend(read_managed_interface_version_strings(
            &entry.path,
            MANAGED_VERSION_READ_MAX,
        ));
    }
    ManagedScanResult::Mono {
        assemblies,
        unparsed,
        symbols: symbols.into_iter().collect(),
        version_strings: versions.into_iter().collect(),
    }
}

// ---------------------------------------------------------------------------------------------
// The family partition (Pitfall 9)
// ---------------------------------------------------------------------------------------------

/// `servedFamiliesFor`: the interface families the shim serves for `arch`.
pub fn served_families_for(arch: ScanArch) -> BTreeSet<&'static str> {
    let rows = match arch {
        ScanArch::X64 => SHIM64_SERVED,
        ScanArch::X86 => SHIM86_SERVED,
    };
    rows.iter().map(|(_, family, _)| *family).collect()
}

/// A run of `[A-Za-z0-9]` at the start of `text`, at least one long: `(Steam[A-Za-z0-9]+)`'s tail.
fn alnum_run(text: &str) -> &str {
    let end = text
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(text.len());
    &text[..end]
}

/// `familyOfManagedImport`: `SteamAPI_I<Family>_...` (a flat method) or `SteamAPI_<Family>_v<ddd>` (a
/// flat accessor) name a `Steam...` family, lowercased; every other name (a lifecycle entry point) none.
fn family_of_managed_import(name: &str) -> Option<String> {
    let family_after = |rest: &str| -> Option<(String, String)> {
        let tail = rest.strip_prefix("Steam")?;
        let run = alnum_run(tail);
        if run.is_empty() {
            return None;
        }
        Some((format!("Steam{run}"), tail[run.len()..].to_string()))
    };
    // /^SteamAPI_I(Steam[A-Za-z0-9]+)_/
    if let Some((family, after)) = name.strip_prefix("SteamAPI_I").and_then(family_after) {
        if after.starts_with('_') {
            return Some(family.to_lowercase());
        }
    }
    // /^SteamAPI_(Steam[A-Za-z0-9]+)_v\d{3}$/
    if let Some((family, after)) = name.strip_prefix("SteamAPI_").and_then(family_after) {
        if let Some(digits) = after.strip_prefix("_v") {
            if digits.len() == 3 && digits.bytes().all(|b| b.is_ascii_digit()) {
                return Some(family.to_lowercase());
            }
        }
    }
    None
}

/// What [`partition_managed_imports`] decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManagedPartition {
    /// The imports the shim must cover, sorted.
    pub required: Vec<String>,
    /// Imports of a family the shim does not serve: counted, never changing the clean/miss class.
    pub unserved_family_count: usize,
}

/// `partitionManagedImports` (D-53-04 amended): a managed import is REQUIRED when it is a lifecycle name
/// (no parsable family) or belongs to a family the shim serves. The served set is compared lowercased.
pub fn partition_managed_imports<N, F>(
    names: &[N],
    served_families: impl IntoIterator<Item = F>,
) -> ManagedPartition
where
    N: AsRef<str>,
    F: AsRef<str>,
{
    let served: BTreeSet<String> = served_families
        .into_iter()
        .map(|f| f.as_ref().to_lowercase())
        .collect();
    let mut required = BTreeSet::new();
    let mut unserved_family_count = 0;
    let unique: BTreeSet<&str> = names.iter().map(AsRef::as_ref).collect();
    for name in unique {
        match family_of_managed_import(name) {
            None => {
                required.insert(name.to_string());
            }
            Some(family) if served.contains(&family) => {
                required.insert(name.to_string());
            }
            Some(_) => unserved_family_count += 1,
        }
    }
    ManagedPartition {
        required: required.into_iter().collect(),
        unserved_family_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(text: &str) -> PathBuf {
        PathBuf::from(text)
    }

    #[test]
    fn containment_is_resolve_and_relative_never_a_text_prefix() {
        let root = p("/b/Bottles/GameLibSteamBridge-1000000");
        for inside in [
            "/b/Bottles/GameLibSteamBridge-1000000/drive_c",
            "/b/Bottles/GameLibSteamBridge-1000000/..foo",
            "/b/Bottles/GameLibSteamBridge-1000000/a/../b",
        ] {
            assert!(is_contained_within(&root, &p(inside)), "{inside}");
        }
        for outside in [
            "/b/Bottles/GameLibSteamBridge-1000000",
            "/b/Bottles/GameLibSteamBridge-10000000",
            "/b/Bottles/GameLibSteamBridge-10000000/drive_c/x",
            "/b/Bottles/GameLibSteamBridge-1000000x",
            "/b/Bottles",
            "/b/Bottles/GameLibSteamBridge-1000000/../x",
            "/b/Bottles/GameLibSteamBridge-1000000/a/../../x",
            "/elsewhere",
        ] {
            assert!(!is_contained_within(&root, &p(outside)), "{outside}");
        }
    }

    #[test]
    fn lexical_resolve_never_climbs_past_the_root() {
        assert_eq!(lexical_resolve(&p("/a/./b/../c")), p("/a/c"));
        assert_eq!(lexical_resolve(&p("/../../a")), p("/a"));
    }

    #[test]
    fn the_walk_root_falls_back_to_the_exe_folder() {
        let bottle = p("/b/bottle");
        let exe = p("/b/bottle/g/game/Game.exe");
        assert_eq!(
            resolve_walk_root(&bottle, &exe, Some(&p("/b/bottle/g/game/.."))),
            p("/b/bottle/g")
        );
        for root in [
            Some(p("/elsewhere")),
            Some(p("")),
            Some(p("/b/bottle")),
            None,
        ] {
            assert_eq!(
                resolve_walk_root(&bottle, &exe, root.as_deref()),
                p("/b/bottle/g/game")
            );
        }
    }

    #[test]
    fn a_managed_import_is_required_unless_its_family_is_unserved() {
        let names = [
            "SteamAPI_Init",
            "SteamAPI_ISteamUser_GetSteamID",
            "SteamAPI_ISteamUGC_CreateQueryAllUGCRequestPage",
            "SteamAPI_SteamUser_v023",
            "SteamAPI_SteamUser_v23",
            "SteamAPI_ISteam_X",
            "NotASteamName",
            "SteamAPI_Init",
        ];
        let part = partition_managed_imports(&names, ["STEAMUSER"]);
        assert_eq!(
            part.required,
            vec![
                "NotASteamName",
                "SteamAPI_ISteamUser_GetSteamID",
                "SteamAPI_ISteam_X",
                "SteamAPI_Init",
                "SteamAPI_SteamUser_v023",
                "SteamAPI_SteamUser_v23",
            ]
        );
        assert_eq!(part.unserved_family_count, 1);
    }

    #[test]
    fn the_managed_cap_text_names_a_path_and_its_reason_does_not() {
        let warning = WalkWarning::ManagedCap {
            managed_dir: p("/x/Managed"),
        };
        assert!(warning.message().contains("/x/Managed"));
        assert!(!warning.reason().contains('/'));
        let warning = WalkWarning::ImporterCap {
            label: "1000000".to_string(),
        };
        assert!(warning.message().ends_with("remaining files not scanned"));
    }

    #[test]
    fn a_missing_root_walks_to_nothing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let missing = dir.path().join("not-there");
        assert!(find_runtime_loaded_steam_api_dlls(&missing, &[]).is_empty());
        assert!(find_unreal_layout(dir.path(), dir.path()).is_none());
    }
}
