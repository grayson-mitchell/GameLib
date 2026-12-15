//! The CLR header, the launch arch of a PE and the steam_api / steam_api64 DllImport entry points
//! of a Mono (.NET) assembly, ported from managedImports.ts (Phase 53-02, D-53-04, D-53-10).
//!
//! The metadata is parsed as bytes: the ECMA-335 CLI header, the `#~` tables, ModuleRef (0x1A) and
//! ImplMap (0x1C). Nothing is loaded or executed. The assembly is attacker-shaped (T-95-08), so
//! every read is a bounded ranged read over a `RangeRead` (never a whole-file read), every offset
//! and count is checked against the file, streams, rows and the total bytes asked for are capped,
//! and a string read stays inside its heap. A malformed or oversized input is a result
//! (`parsed: false`, `None`), never a panic.

use crate::reader::RangeRead;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// CLR header flag: pure IL, no native code (AnyCPU is only possible then).
const COMIMAGE_FLAGS_ILONLY: u32 = 0x1;
/// CLR header flag: the image must run as 32-bit.
const COMIMAGE_FLAGS_32BITREQUIRED: u32 = 0x2;
/// CLR header flag: the image prefers 32-bit (AnyCPU "Prefer 32-bit").
const COMIMAGE_FLAGS_32BITPREFERRED: u32 = 0x20000;

const MAX_SECTIONS: u32 = 96;
const MAX_STREAMS: u16 = 16;
const MAX_ROWS: u32 = 1 << 22;
const MAX_METADATA_BYTES: u64 = 64 * 1024 * 1024;
const MAX_VERSION_LENGTH: u32 = 256;
const MAX_STREAM_NAME: usize = 32;
const MAX_STRING_BYTES: u64 = 512;

const T_MODULE_REF: usize = 0x1a;
const T_IMPL_MAP: usize = 0x1c;

/// The arch a PE launches as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Arch {
    X86,
    X64,
}

/// The CLR header facts of a PE: flags and the metadata location.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClrHeaderInfo {
    pub flags: u32,
    pub metadata_rva: u32,
    pub metadata_size: u32,
}

/// The steam_api / steam_api64 entry points among a managed assembly's imports.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SteamApiImports {
    pub steam_api: Vec<String>,
    pub steam_api64: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedImports {
    /// False when the bytes are not a well-formed PE / CLI image.
    pub parsed: bool,
    pub is_managed: bool,
    /// Lowercased module name (no `.dll`) to its sorted, de-duplicated entry points.
    pub imports_by_module: BTreeMap<String, Vec<String>>,
    pub steam_api_imports: SteamApiImports,
}

fn empty_result(parsed: bool, is_managed: bool) -> ManagedImports {
    ManagedImports {
        parsed,
        is_managed,
        ..ManagedImports::default()
    }
}

/// A read or parse that fell outside what the bytes can hold.
struct Bounds;
type Parse<T> = Result<T, Bounds>;

fn read_exact(r: &mut dyn RangeRead, offset: u64, length: usize) -> Parse<Vec<u8>> {
    r.read_at(offset, length).ok_or(Bounds)
}

fn u16_at(r: &mut dyn RangeRead, offset: u64) -> Parse<u16> {
    let b = read_exact(r, offset, 2)?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(r: &mut dyn RangeRead, offset: u64) -> Parse<u32> {
    let b = read_exact(r, offset, 4)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn le_u32(b: &[u8], at: usize) -> Parse<u32> {
    let s = b.get(at..at + 4).ok_or(Bounds)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn le_u16(b: &[u8], at: usize) -> Parse<u16> {
    let s = b.get(at..at + 2).ok_or(Bounds)?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

struct Section {
    va: u64,
    span: u64,
    raw_ptr: u64,
}

struct PeLayout {
    dirs_offset: u64,
    number_of_rva_and_sizes: u32,
    sections: Vec<Section>,
}

fn read_pe_layout(r: &mut dyn RangeRead) -> Parse<PeLayout> {
    let mz = read_exact(r, 0, 2)?;
    if mz[0] != 0x4d || mz[1] != 0x5a {
        return Err(Bounds);
    }
    let pe_offset = u64::from(u32_at(r, 0x3c)?);
    if u32_at(r, pe_offset)? != 0x0000_4550 {
        return Err(Bounds);
    }
    let number_of_sections = u32::from(u16_at(r, pe_offset + 6)?);
    let size_of_optional_header = u64::from(u16_at(r, pe_offset + 20)?);
    let opt = pe_offset + 24;
    let (rva_count_offset, dirs_offset) = match u16_at(r, opt)? {
        0x10b => (opt + 92, opt + 96),
        0x20b => (opt + 108, opt + 112),
        _ => return Err(Bounds),
    };
    let number_of_rva_and_sizes = u32_at(r, rva_count_offset)?;
    let section_table = opt + size_of_optional_header;
    let mut sections = Vec::new();
    for i in 0..number_of_sections.min(MAX_SECTIONS) {
        let base = section_table + u64::from(i) * 40;
        let virtual_size = u32_at(r, base + 8)?;
        let va = u32_at(r, base + 12)?;
        let size_of_raw_data = u32_at(r, base + 16)?;
        let raw_ptr = u32_at(r, base + 20)?;
        sections.push(Section {
            va: u64::from(va),
            span: u64::from(if virtual_size > 0 {
                virtual_size
            } else {
                size_of_raw_data
            }),
            raw_ptr: u64::from(raw_ptr),
        });
    }
    Ok(PeLayout {
        dirs_offset,
        number_of_rva_and_sizes,
        sections,
    })
}

fn rva_to_offset(sections: &[Section], rva: u32) -> Parse<u64> {
    let rva = u64::from(rva);
    let s = sections
        .iter()
        .find(|s| s.va <= rva && rva < s.va + s.span)
        .ok_or(Bounds)?;
    Ok(s.raw_ptr + (rva - s.va))
}

struct ClrHeader {
    info: ClrHeaderInfo,
    metadata_offset: u64,
}

/// `Err` on malformed bytes; `Ok(None)` when there is no CLR header.
fn clr_header_or_err(r: &mut dyn RangeRead, layout: &PeLayout) -> Parse<Option<ClrHeader>> {
    if layout.number_of_rva_and_sizes < 15 {
        return Ok(None);
    }
    let clr_rva = u32_at(r, layout.dirs_offset + 14 * 8)?;
    let clr_size = u32_at(r, layout.dirs_offset + 14 * 8 + 4)?;
    if clr_rva == 0 || clr_size == 0 {
        return Ok(None);
    }
    let clr_offset = rva_to_offset(&layout.sections, clr_rva)?;
    let flags = u32_at(r, clr_offset + 16)?;
    let metadata_rva = u32_at(r, clr_offset + 8)?;
    let metadata_size = u32_at(r, clr_offset + 12)?;
    let metadata_offset = if metadata_rva == 0 {
        0
    } else {
        rva_to_offset(&layout.sections, metadata_rva)?
    };
    Ok(Some(ClrHeader {
        info: ClrHeaderInfo {
            flags,
            metadata_rva,
            metadata_size,
        },
        metadata_offset,
    }))
}

/// The CLR header facts of a PE, or `None` when the bytes are not a well-formed PE or carry no CLR
/// header.
pub fn read_pe_clr_header(r: &mut dyn RangeRead) -> Option<ClrHeaderInfo> {
    let layout = read_pe_layout(r).ok()?;
    clr_header_or_err(r, &layout).ok()?.map(|h| h.info)
}

/// D-53-10 (amended): the arch a PE actually launches as. An I386 machine with an IL-only CLR
/// header is AnyCPU, which runs as x64 on a 64-bit host unless the CLR flags demand or prefer
/// 32-bit; an I386 image without ILONLY is mixed-mode C++/CLI and stays x86 (53-13 WR-02). Every
/// other input keeps its machine arch.
pub fn effective_launch_arch(machine: Option<Arch>, clr_flags: Option<u32>) -> Option<Arch> {
    if let (Some(Arch::X86), Some(flags)) = (machine, clr_flags) {
        let bit32 = COMIMAGE_FLAGS_32BITREQUIRED | COMIMAGE_FLAGS_32BITPREFERRED;
        if flags & COMIMAGE_FLAGS_ILONLY != 0 && flags & bit32 == 0 {
            return Some(Arch::X64);
        }
    }
    machine
}

fn machine_arch(r: &mut dyn RangeRead) -> Parse<Option<Arch>> {
    let mz = read_exact(r, 0, 2)?;
    if mz[0] != 0x4d || mz[1] != 0x5a {
        return Ok(None);
    }
    let pe_offset = u64::from(u32_at(r, 0x3c)?);
    if u32_at(r, pe_offset)? != 0x0000_4550 {
        return Ok(None);
    }
    Ok(match u16_at(r, pe_offset + 4)? {
        0x14c => Some(Arch::X86),
        0x8664 => Some(Arch::X64),
        _ => None,
    })
}

/// `effective_launch_arch` over a PE read in place. The machine type comes from the COFF header
/// alone: a PE too sparse for the full optional-header layout still has an honest arch.
pub fn read_pe_effective_arch(r: &mut dyn RangeRead) -> Option<Arch> {
    let arch = machine_arch(r).ok()??;
    if arch != Arch::X86 {
        return Some(arch);
    }
    let flags = read_pe_clr_header(r).map(|c| c.flags);
    effective_launch_arch(Some(arch), flags)
}

// ECMA-335 II.24.2.6 coded index tag lists, as table numbers.
const TYPE_DEF_OR_REF: &[usize] = &[0x02, 0x01, 0x1b];
const RESOLUTION_SCOPE: &[usize] = &[0x00, 0x1a, 0x23, 0x01];
const HAS_CONSTANT: &[usize] = &[0x04, 0x08, 0x17];
const HAS_CUSTOM_ATTRIBUTE: &[usize] = &[
    0x06, 0x04, 0x01, 0x02, 0x08, 0x09, 0x0a, 0x00, 0x0e, 0x17, 0x14, 0x11, 0x1a, 0x1b, 0x20, 0x23,
    0x26, 0x27, 0x28, 0x2a, 0x2c, 0x2b,
];
const HAS_FIELD_MARSHAL: &[usize] = &[0x04, 0x08];
const HAS_DECL_SECURITY: &[usize] = &[0x02, 0x06, 0x20];
const MEMBER_REF_PARENT: &[usize] = &[0x02, 0x01, 0x1a, 0x06, 0x1b];
const HAS_SEMANTICS: &[usize] = &[0x14, 0x17];
const METHOD_DEF_OR_REF: &[usize] = &[0x06, 0x0a];
const MEMBER_FORWARDED: &[usize] = &[0x04, 0x06];
const CUSTOM_ATTRIBUTE_TYPE: &[usize] = &[0x06, 0x0a];

/// The row size of every table up to ImplMap, and the width of a `#Strings` index.
fn table_row_sizes(heap_sizes: u8, rows: &[u32; 64]) -> ([u64; T_IMPL_MAP + 1], u64) {
    let str_w: u64 = if heap_sizes & 1 != 0 { 4 } else { 2 };
    let guid: u64 = if heap_sizes & 2 != 0 { 4 } else { 2 };
    let blob: u64 = if heap_sizes & 4 != 0 { 4 } else { 2 };
    let idx = |t: usize| -> u64 {
        if rows[t] >= 65536 {
            4
        } else {
            2
        }
    };
    let coded = |tables: &[usize], bits: u32| -> u64 {
        let max = tables.iter().map(|&t| rows[t]).max().unwrap_or(0);
        if u64::from(max) >= 1u64 << (16 - bits) {
            4
        } else {
            2
        }
    };
    let mut s = [0u64; T_IMPL_MAP + 1];
    s[0x00] = 2 + str_w + 3 * guid;
    s[0x01] = coded(RESOLUTION_SCOPE, 2) + 2 * str_w;
    s[0x02] = 4 + 2 * str_w + coded(TYPE_DEF_OR_REF, 2) + idx(0x04) + idx(0x06);
    s[0x03] = idx(0x04);
    s[0x04] = 2 + str_w + blob;
    s[0x05] = idx(0x06);
    s[0x06] = 8 + str_w + blob + idx(0x08);
    s[0x07] = idx(0x08);
    s[0x08] = 4 + str_w;
    s[0x09] = idx(0x02) + coded(TYPE_DEF_OR_REF, 2);
    s[0x0a] = coded(MEMBER_REF_PARENT, 3) + str_w + blob;
    s[0x0b] = 2 + coded(HAS_CONSTANT, 2) + blob;
    s[0x0c] = coded(HAS_CUSTOM_ATTRIBUTE, 5) + coded(CUSTOM_ATTRIBUTE_TYPE, 3) + blob;
    s[0x0d] = coded(HAS_FIELD_MARSHAL, 1) + blob;
    s[0x0e] = 2 + coded(HAS_DECL_SECURITY, 2) + blob;
    s[0x0f] = 6 + idx(0x02);
    s[0x10] = 4 + idx(0x04);
    s[0x11] = blob;
    s[0x12] = idx(0x02) + idx(0x14);
    s[0x13] = idx(0x14);
    s[0x14] = 2 + str_w + coded(TYPE_DEF_OR_REF, 2);
    s[0x15] = idx(0x02) + idx(0x17);
    s[0x16] = idx(0x17);
    s[0x17] = 2 + str_w + blob;
    s[0x18] = 2 + idx(0x06) + coded(HAS_SEMANTICS, 1);
    s[0x19] = idx(0x02) + 2 * coded(METHOD_DEF_OR_REF, 1);
    s[0x1a] = str_w;
    s[0x1b] = blob;
    s[0x1c] = 2 + coded(MEMBER_FORWARDED, 1) + str_w + idx(T_MODULE_REF);
    (s, str_w)
}

fn normalise_module(name: &str) -> String {
    let lower = name.to_lowercase();
    lower.strip_suffix(".dll").unwrap_or(&lower).to_string()
}

/// A `#Strings` index or table cell of `width` bytes at `at` in `view`.
fn read_idx(view: &[u8], at: usize, width: u64) -> Parse<u64> {
    if width == 4 {
        Ok(u64::from(le_u32(view, at)?))
    } else {
        Ok(u64::from(le_u16(view, at)?))
    }
}

/// The NUL-terminated latin1 string at `idx` in `heap`, never reading past the heap or 512 bytes.
fn read_string(heap: &[u8], idx: u64) -> Parse<String> {
    let size = heap.len() as u64;
    if idx >= size {
        return Err(Bounds);
    }
    let limit = size.min(idx + MAX_STRING_BYTES);
    let mut s = String::new();
    for p in idx..limit {
        let c = heap[p as usize];
        if c == 0 {
            return Ok(s);
        }
        s.push(char::from(c));
    }
    Err(Bounds)
}

struct Stream {
    offset: u64,
    size: u64,
}

fn parse_managed(r: &mut dyn RangeRead, header: &ClrHeader) -> Parse<ManagedImports> {
    let root = header.metadata_offset;
    let metadata_size = u64::from(header.info.metadata_size);
    if header.info.metadata_rva == 0 || metadata_size == 0 {
        return Err(Bounds);
    }
    if metadata_size > MAX_METADATA_BYTES {
        return Err(Bounds);
    }

    // Metadata root: signature, version string, stream headers.
    if u32_at(r, root)? != 0x424a_5342 {
        return Err(Bounds);
    }
    let version_length = u64::from(u32_at(r, root + 12)?);
    if version_length > u64::from(MAX_VERSION_LENGTH) {
        return Err(Bounds);
    }
    let stream_count = u16_at(r, root + 16 + version_length + 2)?;
    if stream_count > MAX_STREAMS {
        return Err(Bounds);
    }
    let mut cursor = root + 16 + version_length + 4;
    let mut streams: BTreeMap<String, Stream> = BTreeMap::new();
    for _ in 0..stream_count {
        let offset = u64::from(u32_at(r, cursor)?);
        let size = u64::from(u32_at(r, cursor + 4)?);
        let name_bytes = read_exact(r, cursor + 8, MAX_STREAM_NAME)?;
        let name_len = name_bytes.iter().position(|&c| c == 0).ok_or(Bounds)?;
        let name: String = name_bytes[..name_len]
            .iter()
            .map(|&c| char::from(c))
            .collect();
        if offset + size > metadata_size {
            return Err(Bounds);
        }
        streams.insert(name, Stream { offset, size });
        cursor += 8 + ((name_len as u64 + 1 + 3) & !3);
    }
    let tilde = streams
        .get("#~")
        .or_else(|| streams.get("#-"))
        .ok_or(Bounds)?;
    let strings = streams.get("#Strings").ok_or(Bounds)?;

    // `#~` header: HeapSizes, Valid bit-vector, row counts.
    let tilde_off = root + tilde.offset;
    let header_bytes = read_exact(r, tilde_off, 24)?;
    let heap_sizes = header_bytes[6];
    let valid_lo = le_u32(&header_bytes, 8)?;
    let valid_hi = le_u32(&header_bytes, 12)?;
    let mut rows = [0u32; 64];
    let mut rows_cursor = tilde_off + 24;
    for (t, row) in rows.iter_mut().enumerate() {
        let bit = if t < 32 {
            (valid_lo >> t) & 1
        } else {
            (valid_hi >> (t - 32)) & 1
        };
        if bit == 0 {
            continue;
        }
        let count = u32_at(r, rows_cursor)?;
        if count > MAX_ROWS {
            return Err(Bounds);
        }
        *row = count;
        rows_cursor += 4;
    }

    let (sizes, str_w) = table_row_sizes(heap_sizes, &rows);
    let mut table_offset = [0u64; T_IMPL_MAP + 1];
    let mut data_cursor = rows_cursor - tilde_off;
    for t in 0..=T_IMPL_MAP {
        table_offset[t] = data_cursor;
        data_cursor += u64::from(rows[t]) * sizes[t];
        if data_cursor > tilde.size {
            return Err(Bounds);
        }
    }

    let heap_len = usize::try_from(strings.size).map_err(|_| Bounds)?;
    let heap = read_exact(r, root + strings.offset, heap_len)?;

    // ModuleRef rows: Name only.
    let mut module_names: Vec<String> = Vec::new();
    let mr_rows = rows[T_MODULE_REF];
    if mr_rows > 0 {
        let len = usize::try_from(u64::from(mr_rows) * sizes[T_MODULE_REF]).map_err(|_| Bounds)?;
        let mr = read_exact(r, tilde_off + table_offset[T_MODULE_REF], len)?;
        for i in 0..mr_rows as usize {
            let at = i * str_w as usize;
            module_names.push(normalise_module(&read_string(
                &heap,
                read_idx(&mr, at, str_w)?,
            )?));
        }
    }

    // ImplMap rows: flags, MemberForwarded, ImportName, ImportScope.
    let mut result = empty_result(true, true);
    let mut by_module: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let im_rows = rows[T_IMPL_MAP];
    if im_rows > 0 {
        let row_size = sizes[T_IMPL_MAP];
        let mf_width: u64 = if rows[0x04].max(rows[0x06]) >= 1 << 15 {
            4
        } else {
            2
        };
        let scope_width: u64 = if mr_rows >= 65536 { 4 } else { 2 };
        let len = usize::try_from(u64::from(im_rows) * row_size).map_err(|_| Bounds)?;
        let im = read_exact(r, tilde_off + table_offset[T_IMPL_MAP], len)?;
        for i in 0..u64::from(im_rows) {
            let base = i * row_size;
            let name_at = usize::try_from(base + 2 + mf_width).map_err(|_| Bounds)?;
            let name = read_string(&heap, read_idx(&im, name_at, str_w)?)?;
            let scope_at = usize::try_from(base + 2 + mf_width + str_w).map_err(|_| Bounds)?;
            let scope = read_idx(&im, scope_at, scope_width)?;
            if scope < 1 || scope > module_names.len() as u64 {
                return Err(Bounds);
            }
            let module = module_names.get(scope as usize - 1).ok_or(Bounds)?;
            by_module.entry(module.clone()).or_default().insert(name);
        }
    }
    for (module, names) in by_module {
        result
            .imports_by_module
            .insert(module, names.into_iter().collect());
    }
    result.steam_api_imports.steam_api = result
        .imports_by_module
        .get("steam_api")
        .cloned()
        .unwrap_or_default();
    result.steam_api_imports.steam_api64 = result
        .imports_by_module
        .get("steam_api64")
        .cloned()
        .unwrap_or_default();
    Ok(result)
}

/// Counts every byte asked for and refuses past `MAX_METADATA_BYTES` (a short read to the parser).
struct Budgeted<'a> {
    inner: &'a mut dyn RangeRead,
    requested: u64,
}

impl RangeRead for Budgeted<'_> {
    fn byte_len(&self) -> u64 {
        self.inner.byte_len()
    }

    fn read_at(&mut self, offset: u64, length: usize) -> Option<Vec<u8>> {
        self.requested = self.requested.saturating_add(length as u64);
        if self.requested > MAX_METADATA_BYTES {
            return None;
        }
        self.inner.read_at(offset, length)
    }
}

/// The steam_api / steam_api64 DllImport entry points of a Mono assembly (D-53-04). A non-managed
/// PE answers `{ parsed: true, is_managed: false }`; anything malformed or over a cap answers
/// `{ parsed: false }`.
pub fn read_managed_steam_api_imports(r: &mut dyn RangeRead) -> ManagedImports {
    let mut counted = Budgeted {
        inner: r,
        requested: 0,
    };
    let parsed = (|| {
        let layout = read_pe_layout(&mut counted)?;
        match clr_header_or_err(&mut counted, &layout)? {
            None => Ok(empty_result(true, false)),
            Some(header) => parse_managed(&mut counted, &header),
        }
    })();
    parsed.unwrap_or_else(|_: Bounds| empty_result(false, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::SliceReader;

    #[test]
    fn arch_rule() {
        let x86 = Some(Arch::X86);
        let x64 = Some(Arch::X64);
        assert_eq!(effective_launch_arch(x86, Some(0x1)), x64);
        assert_eq!(effective_launch_arch(x86, Some(0x3)), x86);
        assert_eq!(effective_launch_arch(x86, Some(0x20001)), x86);
        assert_eq!(effective_launch_arch(x86, Some(0)), x86);
        assert_eq!(effective_launch_arch(x86, None), x86);
        assert_eq!(effective_launch_arch(x64, Some(0x1)), x64);
        assert_eq!(effective_launch_arch(None, Some(0x1)), None);
    }

    #[test]
    fn garbage_is_not_parsed() {
        let bytes = [0xffu8; 64];
        let r = read_managed_steam_api_imports(&mut SliceReader::new(&bytes));
        assert_eq!(r, empty_result(false, false));
        assert_eq!(read_pe_clr_header(&mut SliceReader::new(&bytes)), None);
        assert_eq!(read_pe_effective_arch(&mut SliceReader::new(&[])), None);
    }

    #[test]
    fn module_names_drop_the_dll_suffix_once() {
        assert_eq!(normalise_module("STEAM_API64.DLL"), "steam_api64");
        assert_eq!(normalise_module("steam_api"), "steam_api");
        assert_eq!(normalise_module("a.dll.dll"), "a.dll");
    }
}
