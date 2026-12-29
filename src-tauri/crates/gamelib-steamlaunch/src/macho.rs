//! The Mach-O probes the direct-launch verdict reads (90.2-12): the port of `machoSteamApi.ts` and of
//! `locateMachOBinary` (`utils/macArch.ts`).
//!
//! | TypeScript | Rust |
//! | --- | --- |
//! | `listMachODylibs` | [`list_dylibs`] |
//! | `listMachOCpuTypes` | [`cpu_types`] |
//! | `cpuTypesRunnable` | [`cpu_types_runnable`] |
//! | `machORunnableHere` | [`runnable_here`] |
//! | `machOLinksSteamApi` | [`links_steam_api`] |
//! | `findMacSteamApiFiles` | [`find_mac_steam_api_files`] (the Linux arm's [`find_linux_steam_api_files`]) |
//! | `locateMachOBinary` (`utils/macArch.ts`) | [`locate_macho_binary`] |
//!
//! The bytes are third-party and possibly hostile (T-90.2-25). Every read goes through
//! [`Files::read_range`] with a length this module chose, every load command is bounds-checked with
//! checked arithmetic, and nothing panics: anything that does not parse is `None` /
//! [`Runnable::Unreadable`] / [`Links::Unreadable`], which the verdict treats as "unknown". The TS bounds
//! are kept unchanged: [`MAX_FAT_ARCHES`], [`MAX_SIZEOFCMDS`], the walk's [`WALK_MAX_DEPTH`] and
//! [`WALK_MAX_ENTRIES`].
//!
//! Two reads are not through [`Files`], because `ports.rs` (frozen) has no seam for them: the walk's
//! entry type is `std::fs::symlink_metadata` (the walk never follows a link, the TS `Dirent` type, and
//! [`Files::stat`] follows links), and a directory [`Files::list_dir`] refuses is probed once with
//! `std::fs::read_dir` to tell an unreadable one (skipped, as the TS skipped it) from one holding more
//! than the walk's cap (the TS reached the cap inside it, so the walk ends there). Neither reads file
//! content.
//!
//! Nothing here writes, copies or replaces a steam_api file (DRM boundary).

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use crate::ports::Files;

const MH_MAGIC: u32 = 0xfeed_face;
const MH_MAGIC_64: u32 = 0xfeed_facf;
const MH_CIGAM: u32 = 0xcefa_edfe;
const MH_CIGAM_64: u32 = 0xcffa_edfe;
const FAT_MAGIC: u32 = 0xcafe_babe;
const FAT_MAGIC_64: u32 = 0xcafe_babf;

/// The most fat slices a universal binary may list.
pub const MAX_FAT_ARCHES: u32 = 16;
/// The largest load-command block a slice may declare (1 MiB).
pub const MAX_SIZEOFCMDS: u32 = 1024 * 1024;

/// `LC_LOAD_DYLIB`, `LC_LOAD_WEAK_DYLIB`, `LC_REEXPORT_DYLIB`, `LC_LAZY_LOAD_DYLIB`, `LC_LOAD_UPWARD_DYLIB`.
const DYLIB_COMMANDS: [u32; 5] = [0xc, 0x8000_0018, 0x8000_001f, 0x20, 0x8000_0023];

/// `CPU_TYPE_X86_64`.
pub const CPU_TYPE_X86_64: u32 = 0x0100_0007;
/// `CPU_TYPE_ARM64`.
pub const CPU_TYPE_ARM64: u32 = 0x0100_000c;

/// How deep the shipped-file walk goes below the install folder.
pub const WALK_MAX_DEPTH: usize = 8;
/// How many entries the shipped-file walk looks at in total.
pub const WALK_MAX_ENTRIES: usize = 20_000;

/// The largest `Info.plist` read for its `CFBundleExecutable` (the TS read it whole; a larger one is "no
/// declared name", and the bundle's first file is used, as for a binary plist).
pub const MAX_INFO_PLIST: u64 = 1024 * 1024;

/// The most entries a bundle's `Contents/MacOS` or an install folder is listed with when the binary is
/// located; a folder holding more is "no binary".
pub const MAX_LOCATE_ENTRIES: usize = WALK_MAX_ENTRIES;

/// `Number.MAX_SAFE_INTEGER`: an offset past it is refused, as `readExact` refused it.
const MAX_SAFE_OFFSET: u64 = (1 << 53) - 1;

/// One ranged read: up to `len` bytes from `offset` (fewer at the end of the file).
type RangedRead<'a> = dyn Fn(u64, u64) -> Result<Vec<u8>, String> + 'a;

/// `readExact`: exactly `len` bytes from `offset`, or `None` (a short read, a refused offset, a read error).
fn read_exact(read: &RangedRead<'_>, offset: u64, len: u64) -> Option<Vec<u8>> {
    if offset > MAX_SAFE_OFFSET {
        return None;
    }
    let buf = read(offset, len).ok()?;
    (buf.len() as u64 == len).then_some(buf)
}

fn u32_be(b: &[u8], at: usize) -> Option<u32> {
    let bytes: [u8; 4] = b.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_be_bytes(bytes))
}

fn u32_le(b: &[u8], at: usize) -> Option<u32> {
    let bytes: [u8; 4] = b.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

fn u64_be(b: &[u8], at: usize) -> Option<u64> {
    let bytes: [u8; 8] = b.get(at..at.checked_add(8)?)?.try_into().ok()?;
    Some(u64::from_be_bytes(bytes))
}

/// `listSliceDylibs`: the dylib names one thin slice at `base` loads, or `None`.
fn slice_dylibs(read: &RangedRead<'_>, base: u64) -> Option<Vec<String>> {
    let magic_buf = read_exact(read, base, 4)?;
    let (le, header_size) = match u32_be(&magic_buf, 0)? {
        MH_MAGIC_64 => (false, 32u64),
        MH_MAGIC => (false, 28),
        MH_CIGAM_64 => (true, 32),
        MH_CIGAM => (true, 28),
        _ => return None,
    };
    let header = read_exact(read, base, header_size)?;
    let u32_at = |b: &[u8], at: usize| if le { u32_le(b, at) } else { u32_be(b, at) };
    let ncmds = u32_at(&header, 16)?;
    let sizeofcmds = u32_at(&header, 20)?;
    if sizeofcmds > MAX_SIZEOFCMDS {
        return None;
    }
    let block = read_exact(read, base.checked_add(header_size)?, u64::from(sizeofcmds))?;
    let size = sizeofcmds as usize;

    let mut names = Vec::new();
    let mut pos: usize = 0;
    for _ in 0..ncmds {
        if pos.checked_add(8)? > size {
            return None;
        }
        let cmd = u32_at(&block, pos)?;
        let cmdsize = u32_at(&block, pos + 4)? as usize;
        if cmdsize < 8 || pos.checked_add(cmdsize)? > size {
            return None;
        }
        if DYLIB_COMMANDS.contains(&cmd) {
            if cmdsize < 12 {
                return None;
            }
            let name_off = u32_at(&block, pos + 8)? as usize;
            if name_off < 12 || name_off >= cmdsize {
                return None;
            }
            let start = pos + name_off;
            let end = pos + cmdsize;
            let bytes = block.get(start..end)?;
            let nul = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            names.push(String::from_utf8_lossy(&bytes[..nul]).into_owned());
        }
        pos += cmdsize;
    }
    Some(names)
}

/// `listMachODylibs`: the dylib names a Mach-O loads (the union over a fat binary's slices, in first-seen
/// order), or `None` when the bytes are not a parseable Mach-O.
pub fn list_dylibs(read: &RangedRead<'_>) -> Option<Vec<String>> {
    let magic = u32_be(&read_exact(read, 0, 4)?, 0)?;
    if magic != FAT_MAGIC && magic != FAT_MAGIC_64 {
        return slice_dylibs(read, 0);
    }
    let is64 = magic == FAT_MAGIC_64;
    let nfat = u32_be(&read_exact(read, 4, 4)?, 0)?;
    if nfat == 0 || nfat > MAX_FAT_ARCHES {
        return None;
    }
    let entry_size: usize = if is64 { 32 } else { 20 };
    let table = read_exact(read, 8, u64::from(nfat) * entry_size as u64)?;
    let mut seen = BTreeSet::new();
    let mut union = Vec::new();
    for i in 0..nfat as usize {
        let o = i * entry_size;
        let offset = if is64 {
            u64_be(&table, o + 8)?
        } else {
            u64::from(u32_be(&table, o + 8)?)
        };
        for name in slice_dylibs(read, offset)? {
            if seen.insert(name.clone()) {
                union.push(name);
            }
        }
    }
    Some(union)
}

/// `listMachOCpuTypes`: the CPU type of every slice (thin or fat), or `None` when the bytes are not a
/// Mach-O.
pub fn cpu_types(read: &RangedRead<'_>) -> Option<Vec<u32>> {
    let head = read_exact(read, 0, 8)?;
    let magic = u32_be(&head, 0)?;
    if magic == MH_MAGIC || magic == MH_MAGIC_64 {
        return Some(vec![u32_be(&head, 4)?]);
    }
    if magic == MH_CIGAM || magic == MH_CIGAM_64 {
        return Some(vec![u32_le(&head, 4)?]);
    }
    if magic != FAT_MAGIC && magic != FAT_MAGIC_64 {
        return None;
    }
    let nfat = u32_be(&head, 4)?;
    if nfat == 0 || nfat > MAX_FAT_ARCHES {
        return None;
    }
    let entry_size: usize = if magic == FAT_MAGIC_64 { 32 } else { 20 };
    let table = read_exact(read, 8, u64::from(nfat) * entry_size as u64)?;
    (0..nfat as usize)
        .map(|i| u32_be(&table, i * entry_size))
        .collect()
}

/// `cpuTypesRunnable`: arm64 natively or x86_64 (through Rosetta) on Apple silicon, x86_64 on Intel. An
/// i386- or PPC-only binary is not runnable (macOS dropped 32-bit in Catalina).
pub fn cpu_types_runnable(types: &[u32], host_arch: &str) -> bool {
    types
        .iter()
        .any(|&t| t == CPU_TYPE_X86_64 || (host_arch == "arm64" && t == CPU_TYPE_ARM64))
}

/// Whether a binary can execute on this Mac.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runnable {
    Yes,
    No,
    Unreadable,
}

/// `machORunnableHere`: whether the Mach-O at `path` has a slice `host_arch` can run.
pub fn runnable_here(files: &dyn Files, path: &Path, host_arch: &str) -> Runnable {
    let read = |offset: u64, len: u64| files.read_range(path, offset, len);
    match cpu_types(&read) {
        None => Runnable::Unreadable,
        Some(types) if cpu_types_runnable(&types, host_arch) => Runnable::Yes,
        Some(_) => Runnable::No,
    }
}

/// Whether a binary loads a `libsteam_api` dylib.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Links {
    Links,
    Clean,
    Unreadable,
}

/// `machOLinksSteamApi`: whether the Mach-O at `path` loads a dylib whose file name holds `steam_api`
/// (case-insensitive).
pub fn links_steam_api(files: &dyn Files, path: &Path) -> Links {
    let read = |offset: u64, len: u64| files.read_range(path, offset, len);
    match list_dylibs(&read) {
        None => Links::Unreadable,
        Some(names) => {
            let links = names.iter().any(|n| {
                let base = n.rsplit('/').next().unwrap_or(n);
                base.to_lowercase().contains("steam_api")
            });
            if links {
                Links::Links
            } else {
                Links::Clean
            }
        }
    }
}

/// `STEAM_API_NAME` over a lowercased entry name: `(lib)?steam_api(64)?.(dylib|bundle|framework)`.
fn is_steam_api_name(lower: &str) -> bool {
    let rest = lower.strip_prefix("lib").unwrap_or(lower);
    let Some(rest) = rest.strip_prefix("steam_api") else {
        return false;
    };
    let rest = rest.strip_prefix("64").unwrap_or(rest);
    matches!(rest, ".dylib" | ".bundle" | ".framework")
}

/// The walk's state: which lowercased names it keeps, what it found and how many entries it has looked at.
struct Walk<'a> {
    files: &'a dyn Files,
    wanted: fn(&str) -> bool,
    found: Vec<PathBuf>,
    seen: usize,
}

impl Walk<'_> {
    fn walk(&mut self, dir: &Path, depth: usize) {
        let names = match self.files.list_dir(dir, WALK_MAX_ENTRIES) {
            Ok(names) => names,
            // Unreadable: skipped, as the TS `readdir` failure was. Listable but refused: it holds more
            // entries than the whole cap, which the TS walk would have used up inside it.
            Err(_) => {
                if std::fs::read_dir(dir).is_ok() {
                    self.seen = WALK_MAX_ENTRIES;
                }
                return;
            }
        };
        for name in names {
            if self.seen >= WALK_MAX_ENTRIES {
                return;
            }
            self.seen += 1;
            let full = dir.join(&name);
            let Ok(meta) = std::fs::symlink_metadata(&full) else {
                continue;
            };
            let kind = meta.file_type();
            if kind.is_symlink() {
                continue;
            }
            if (kind.is_dir() || kind.is_file()) && (self.wanted)(&name.to_lowercase()) {
                self.found.push(full);
                continue;
            }
            if kind.is_dir() && depth < WALK_MAX_DEPTH {
                self.walk(&full, depth + 1);
            }
        }
    }
}

/// `findMacSteamApiFiles`: the shipped Steam API libraries (a file, or a bundle or framework folder) under
/// `root`, walked in name order, never through a link, at most [`WALK_MAX_DEPTH`] folders deep and
/// [`WALK_MAX_ENTRIES`] entries in all.
pub fn find_mac_steam_api_files(files: &dyn Files, root: &Path) -> Vec<PathBuf> {
    find_shipped(files, root, is_steam_api_name)
}

/// The shipped Linux Steam API libraries (`libsteam_api.so`, versioned or not) under `root`, by the walk and
/// the bounds of [`find_mac_steam_api_files`] (quick 261229-vij).
pub fn find_linux_steam_api_files(files: &dyn Files, root: &Path) -> Vec<PathBuf> {
    find_shipped(files, root, |lower| lower.starts_with("libsteam_api.so"))
}

fn find_shipped(files: &dyn Files, root: &Path, wanted: fn(&str) -> bool) -> Vec<PathBuf> {
    let mut walk = Walk {
        files,
        wanted,
        found: Vec::new(),
        seen: 0,
    };
    walk.walk(root, 0);
    walk.found
}

// ---------------------------------------------------------------------------------------------
// Locating the binary (`locateMachOBinary`)
// ---------------------------------------------------------------------------------------------

/// Lexical `path.resolve(base, rel)` for an absolute `base`: no filesystem access.
pub(crate) fn resolve_lexical(base: &Path, rel: &str) -> PathBuf {
    let joined = base.join(rel);
    let mut out = PathBuf::new();
    for c in joined.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// `path.relative(from, to)`'s escape test, lexically: `None` when `to` is not inside `from` (the TS
/// `rel.split(sep)[0] === '..' || isAbsolute(rel)`), else the relative part (empty for `from` itself).
pub(crate) fn relative_inside(from: &Path, to: &Path) -> Option<PathBuf> {
    let from = resolve_lexical(from, ".");
    let to = resolve_lexical(to, ".");
    let rel = to.strip_prefix(&from).ok()?.to_path_buf();
    // The first segment, as `macArch.ts` and `launchWithoutSteam.ts` compare it since quick 261204-9n7
    // (merged in 90.2-28): a first segment that merely begins with two dots is inside.
    if matches!(rel.components().next(), Some(Component::ParentDir)) {
        return None;
    }
    Some(rel)
}

/// `bundleExecutableName`: the `CFBundleExecutable` of an XML `Info.plist`, only a bare file name.
fn bundle_executable_name(files: &dyn Files, bundle: &Path) -> Option<String> {
    let bytes = files
        .read(&bundle.join("Contents").join("Info.plist"), MAX_INFO_PLIST)
        .ok()?;
    let xml = String::from_utf8_lossy(&bytes);
    const KEY: &str = "<key>CFBundleExecutable</key>";
    let after = xml[xml.find(KEY)? + KEY.len()..].trim_start();
    let after = after.strip_prefix("<string>")?;
    let end = after.find('<')?;
    if !after[end..].starts_with("</string>") || end == 0 {
        return None;
    }
    let name = after[..end].trim();
    let bare = !name.is_empty() && name != ".." && name != "." && !name.contains(['/', '\\']);
    bare.then(|| name.to_string())
}

/// `firstBundleBinary`: the bundle's declared executable when it exists, else the first entry of its
/// `Contents/MacOS` (in name order).
fn first_bundle_binary(files: &dyn Files, bundle: &Path) -> Option<PathBuf> {
    let mac_os = bundle.join("Contents").join("MacOS");
    files.stat(&mac_os)?;
    if let Some(declared) = bundle_executable_name(files, bundle) {
        let path = mac_os.join(&declared);
        if files.stat(&path).is_some() {
            return Some(path);
        }
    }
    let names = files.list_dir(&mac_os, MAX_LOCATE_ENTRIES).ok()?;
    names.first().map(|first| mac_os.join(first))
}

/// `locateMachOBinary`: the installed Mach-O binary to inspect. A launch executable (resolved against the
/// install folder, refused when it escapes it) is preferred: a `.app` through its bundle, anything else when
/// it exists. Otherwise the install folder itself when it is a `.app`, else its first top-level `.app`.
pub fn locate_macho_binary(
    files: &dyn Files,
    install_path: &Path,
    launch_executable: Option<&str>,
) -> Option<PathBuf> {
    if let Some(exe) = launch_executable.filter(|e| !e.is_empty()) {
        let candidate = resolve_lexical(install_path, exe);
        if relative_inside(install_path, &candidate).is_none() {
            log::warn!(
                "locateMachOBinary rejected a launch executable that escapes the install folder; skipping"
            );
        } else if exe.ends_with(".app") {
            if let Some(bin) = first_bundle_binary(files, &candidate) {
                return Some(bin);
            }
        } else if files.stat(&candidate).is_some() {
            return Some(candidate);
        }
    }
    if install_path.to_string_lossy().ends_with(".app") {
        return first_bundle_binary(files, install_path);
    }
    let names = files.list_dir(install_path, MAX_LOCATE_ENTRIES).ok()?;
    let app = names.into_iter().find(|n| n.ends_with(".app"))?;
    first_bundle_binary(files, &install_path.join(app))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn over(bytes: &[u8]) -> impl Fn(u64, u64) -> Result<Vec<u8>, String> + '_ {
        move |offset, len| {
            let start = (offset as usize).min(bytes.len());
            let end = start.saturating_add(len as usize).min(bytes.len());
            Ok(bytes[start..end].to_vec())
        }
    }

    fn dylib_cmd(name: &str) -> Vec<u8> {
        let mut name_bytes = name.as_bytes().to_vec();
        name_bytes.push(0);
        let cmdsize = (24 + name_bytes.len()).div_ceil(8) * 8;
        let mut b = vec![0u8; cmdsize];
        b[0..4].copy_from_slice(&0xcu32.to_le_bytes());
        b[4..8].copy_from_slice(&(cmdsize as u32).to_le_bytes());
        b[8..12].copy_from_slice(&24u32.to_le_bytes());
        b[24..24 + name_bytes.len()].copy_from_slice(&name_bytes);
        b
    }

    fn thin(cpu: u32, dylibs: &[&str]) -> Vec<u8> {
        let cmds: Vec<u8> = dylibs.iter().flat_map(|d| dylib_cmd(d)).collect();
        let mut header = vec![0u8; 32];
        header[0..4].copy_from_slice(&MH_MAGIC_64.to_le_bytes());
        header[4..8].copy_from_slice(&cpu.to_le_bytes());
        header[16..20].copy_from_slice(&(dylibs.len() as u32).to_le_bytes());
        header[20..24].copy_from_slice(&(cmds.len() as u32).to_le_bytes());
        header.extend(cmds);
        header
    }

    #[test]
    fn a_thin_slice_lists_its_dylibs_and_cpu() {
        let bin = thin(
            CPU_TYPE_ARM64,
            &["/usr/lib/libSystem.B.dylib", "@rpath/libsteam_api.dylib"],
        );
        let read = over(&bin);
        assert_eq!(
            list_dylibs(&read),
            Some(vec![
                "/usr/lib/libSystem.B.dylib".to_string(),
                "@rpath/libsteam_api.dylib".to_string()
            ])
        );
        assert_eq!(cpu_types(&read), Some(vec![CPU_TYPE_ARM64]));
    }

    #[test]
    fn a_hostile_header_is_refused_not_read() {
        // sizeofcmds over the cap.
        let mut bin = thin(CPU_TYPE_ARM64, &[]);
        bin[20..24].copy_from_slice(&(MAX_SIZEOFCMDS + 1).to_le_bytes());
        assert_eq!(list_dylibs(&over(&bin)), None);
        // A load command that claims to run past the block.
        let mut bin = thin(CPU_TYPE_ARM64, &["x"]);
        bin[32 + 4..32 + 8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(list_dylibs(&over(&bin)), None);
        // Too many fat slices.
        let mut fat = vec![0u8; 8];
        fat[0..4].copy_from_slice(&FAT_MAGIC.to_be_bytes());
        fat[4..8].copy_from_slice(&(MAX_FAT_ARCHES + 1).to_be_bytes());
        assert_eq!(list_dylibs(&over(&fat)), None);
        assert_eq!(cpu_types(&over(&fat)), None);
        // A fat64 slice offset past any safe integer.
        let mut fat64 = vec![0u8; 8 + 32];
        fat64[0..4].copy_from_slice(&FAT_MAGIC_64.to_be_bytes());
        fat64[4..8].copy_from_slice(&1u32.to_be_bytes());
        fat64[16..24].copy_from_slice(&u64::MAX.to_be_bytes());
        assert_eq!(list_dylibs(&over(&fat64)), None);
        // Not a Mach-O at all.
        assert_eq!(cpu_types(&over(b"#!/bin/sh\n")), None);
    }

    #[test]
    fn runnable_follows_the_host_arch() {
        assert!(cpu_types_runnable(&[CPU_TYPE_ARM64], "arm64"));
        assert!(!cpu_types_runnable(&[CPU_TYPE_ARM64], "x64"));
        assert!(cpu_types_runnable(&[CPU_TYPE_X86_64], "x64"));
        assert!(cpu_types_runnable(&[CPU_TYPE_X86_64], "arm64"));
        assert!(!cpu_types_runnable(&[0x7], "arm64"));
    }

    #[test]
    fn the_steam_api_name_matches_the_ts_pattern() {
        for yes in [
            "libsteam_api.dylib",
            "steam_api.bundle",
            "libsteam_api64.framework",
            "steam_api64.dylib",
        ] {
            assert!(is_steam_api_name(yes), "{yes}");
        }
        for no in [
            "libsteam_api.so",
            "steam_api.dll",
            "xsteam_api.dylib",
            "libsteam_api.dylib.bak",
        ] {
            assert!(!is_steam_api_name(no), "{no}");
        }
    }

    #[test]
    fn relative_inside_refuses_an_escape() {
        let root = Path::new("/games/Oracle Game");
        assert!(relative_inside(root, Path::new("/games/Oracle Game/a/b")).is_some());
        assert!(relative_inside(root, Path::new("/games/Other")).is_none());
        assert!(relative_inside(root, Path::new("/games/Oracle Game/../Other")).is_none());
        // Quick 261204-9n7: a folder named like `..x` is inside.
        assert!(relative_inside(root, Path::new("/games/Oracle Game/..x")).is_some());
        assert_eq!(
            relative_inside(root, root).map(|p| p.as_os_str().is_empty()),
            Some(true)
        );
    }
}
