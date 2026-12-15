//! The pure x64 ntdll detour applier (`ntdllPatch.ts`, Phase 56 plan 06, the NotProton layout).
//!
//! Bytes in, bytes out: [`apply_ntdll_patch`] never writes a file, never spawns and never panics. It adds one section
//! to a copy of the clean image, copies the detour payload into it, and overwrites the nine stolen bytes at the hook
//! site with a near jump to the section. Anything not recognised exactly is refused, in the TypeScript's own check
//! order, each with the TypeScript's reason word.
//!
//! The row pins the input (size, clean sha256, payload sha256) and the output (patched sha256), so a modified or
//! unknown ntdll can only be refused (T-97.1-01);
//! [`find_ntdll_patch_row`](super::patch_table::find_ntdll_patch_row) is what keeps an unlisted CrossOver build from
//! reaching here at all (D-08).
//!
//! **Deltas from the TypeScript** (only the first differs on a recorded case):
//! - the size refusal names no numbers (`clean size differs from pinned size`): a reason is a fixed word here, so no
//!   value reaches a log (T-28-04). The TypeScript's interpolates both sizes; `drm_ntdll/deltas.json` records it;
//! - the TypeScript's `catch` (`internal: <message>`) covers a Node `RangeError` from an out-of-range write or an
//!   allocation it cannot make. Every read here is bounds-checked and every written value is checked, so the same
//!   inputs refuse with a fixed `internal: ...` word instead, and a patched image above [`MAX_PATCHED_IMAGE`] is
//!   refused rather than allocated. A row whose hashes pin a real ntdll never reaches either.

use sha2::{Digest, Sha256};

use super::patch_table::NtdllPatchRow;

/// The largest patched image this will build (256 MiB): an ntdll is under a megabyte, so an image or row that asks for
/// more is not one this patch was measured against.
pub const MAX_PATCHED_IMAGE: u64 = 256 * 1024 * 1024;

/// What [`apply_ntdll_patch`] answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NtdllPatchResult {
    /// The patched image and its sha256 (lowercase hex), already checked against the row's `patched_sha256`.
    Patched { bytes: Vec<u8>, sha256: String },
    /// Nothing was patched, for this fixed reason.
    Refused(&'static str),
}

/// A sha256, lowercase hex.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex_lower(&Sha256::digest(bytes))
}

fn hex_lower(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

const INTERNAL_READ: &str = "internal: read past the end of the image";
const INTERNAL_RANGE: &str = "internal: a patched value is out of range";
const INTERNAL_TOO_LARGE: &str = "internal: the patched image is too large";

fn le_u16(b: &[u8], at: u64) -> Result<u16, &'static str> {
    let at = usize::try_from(at).map_err(|_| INTERNAL_READ)?;
    let end = at.checked_add(2).ok_or(INTERNAL_READ)?;
    let s = b.get(at..end).ok_or(INTERNAL_READ)?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn le_u32(b: &[u8], at: u64) -> Result<u32, &'static str> {
    let at = usize::try_from(at).map_err(|_| INTERNAL_READ)?;
    let end = at.checked_add(4).ok_or(INTERNAL_READ)?;
    let s = b.get(at..end).ok_or(INTERNAL_READ)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn put(b: &mut [u8], at: u64, bytes: &[u8]) -> Result<(), &'static str> {
    let at = usize::try_from(at).map_err(|_| INTERNAL_READ)?;
    let end = at.checked_add(bytes.len()).ok_or(INTERNAL_READ)?;
    b.get_mut(at..end)
        .ok_or(INTERNAL_READ)?
        .copy_from_slice(bytes);
    Ok(())
}

/// Applies `row`'s patch to `clean` with `payload` as the new section's contents.
#[must_use]
pub fn apply_ntdll_patch(
    clean: &[u8],
    payload: &[u8],
    row: &NtdllPatchRow<'_>,
) -> NtdllPatchResult {
    match patch(clean, payload, row) {
        Ok(bytes) => {
            let sha256 = sha256_hex(&bytes);
            NtdllPatchResult::Patched { bytes, sha256 }
        }
        Err(reason) => NtdllPatchResult::Refused(reason),
    }
}

fn patch(clean: &[u8], payload: &[u8], row: &NtdllPatchRow<'_>) -> Result<Vec<u8>, &'static str> {
    if clean.len() != row.clean_size {
        return Err("clean size differs from pinned size");
    }
    if sha256_hex(clean) != row.clean_sha256 {
        return Err("clean sha256 differs from pinned value");
    }
    if sha256_hex(payload) != row.payload_sha256 {
        return Err("payload sha256 differs from pinned value");
    }
    if payload.len() as u64 > u64::from(row.section_raw_size) {
        return Err("payload is longer than the section raw size");
    }

    let len = clean.len() as u64;
    if len < 0x40 {
        return Err("PE too short for a DOS header");
    }
    let pe = u64::from(le_u32(clean, 0x3c)?);
    if pe + 24 > len {
        return Err("e_lfanew points past the end of the file");
    }
    if le_u32(clean, pe)? != 0x4550 {
        return Err("missing PE signature");
    }
    let num_sections = u64::from(le_u16(clean, pe + 6)?);
    let size_of_optional = u64::from(le_u16(clean, pe + 20)?);
    let opt = pe + 24;
    let tbl = opt + size_of_optional;
    if opt + 64 > len || tbl + num_sections * 40 > len {
        return Err("PE headers extend past the end of the file");
    }
    let file_align = u64::from(le_u32(clean, opt + 36)?);
    let size_of_image = le_u32(clean, opt + 56)?;
    let size_of_headers = u64::from(le_u32(clean, opt + 60)?);
    if file_align == 0 {
        return Err("FileAlignment is zero");
    }

    let slot = tbl + num_sections * 40;
    if slot + 40 > size_of_headers || slot + 40 > len {
        return Err("no room for a new section header below SizeOfHeaders");
    }
    // `slot + 40 <= len` above, so the slice is in range.
    if clean[slot as usize..(slot + 40) as usize]
        .iter()
        .any(|&byte| byte != 0)
    {
        return Err("section header slot is not zero");
    }

    // Locate the hook site through the original section table.
    let hook_rva = u64::from(row.hook_rva);
    let mut hook_off: Option<u64> = None;
    for i in 0..num_sections {
        let en = tbl + i * 40;
        let vs = u64::from(le_u32(clean, en + 8)?);
        let va = u64::from(le_u32(clean, en + 12)?);
        let rs = u64::from(le_u32(clean, en + 16)?);
        let ro = u64::from(le_u32(clean, en + 20)?);
        if rs == 0 || ro == 0 {
            continue;
        }
        if hook_rva >= va && hook_rva < va + vs.max(rs) {
            hook_off = Some(ro + hook_rva - va);
            break;
        }
    }
    let hook_off = match hook_off {
        Some(off) if off + 9 <= len => off,
        _ => return Err("hook RVA does not map into the file"),
    };
    if hex_lower(&clean[hook_off as usize..(hook_off + 9) as usize]) != row.stolen_bytes {
        return Err("bytes at the hook site differ from the stolen bytes");
    }

    let raw = len.div_ceil(file_align) * file_align;
    let raw_u32 = u32::try_from(raw).map_err(|_| INTERNAL_RANGE)?;
    let total = raw + u64::from(row.section_raw_size);
    if total > MAX_PATCHED_IMAGE {
        return Err(INTERNAL_TOO_LARGE);
    }
    let new_sections = u16::try_from(num_sections + 1).map_err(|_| INTERNAL_RANGE)?;
    let new_size_of_image = size_of_image
        .checked_add(row.section_virtual_size)
        .ok_or(INTERNAL_RANGE)?;
    let jump_rel = i32::try_from(i64::from(row.section_rva) - (i64::from(row.hook_rva) + 5))
        .map_err(|_| INTERNAL_RANGE)?;

    let mut out = clean.to_vec();
    let mut hdr = [0u8; 40];
    // `Buffer.write(name, 0, 8, 'latin1')`: one byte per character (its low byte), at most eight.
    for (slot_byte, ch) in hdr.iter_mut().zip(row.section_name.chars().take(8)) {
        *slot_byte = (u32::from(ch) & 0xff) as u8;
    }
    hdr[8..12].copy_from_slice(&row.section_virtual_size.to_le_bytes());
    hdr[12..16].copy_from_slice(&row.section_rva.to_le_bytes());
    hdr[16..20].copy_from_slice(&row.section_raw_size.to_le_bytes());
    hdr[20..24].copy_from_slice(&raw_u32.to_le_bytes());
    hdr[36..40].copy_from_slice(&row.section_characteristics.to_le_bytes());
    put(&mut out, slot, &hdr)?;
    put(&mut out, pe + 6, &new_sections.to_le_bytes())?;
    put(&mut out, opt + 56, &new_size_of_image.to_le_bytes())?;

    // `raw >= len` (a round up), so this only grows the image.
    out.resize(total as usize, 0);
    put(&mut out, raw, payload)?;
    let mut jump = [0xccu8; 9];
    jump[0] = 0xe9;
    jump[1..5].copy_from_slice(&jump_rel.to_le_bytes());
    put(&mut out, hook_off, &jump)?;

    if sha256_hex(&out) != row.patched_sha256 {
        return Err("patched sha256 differs from pinned value");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PE: usize = 0x80;
    const OPT: usize = PE + 24;
    const TBL: usize = OPT + 0xf0;
    const NSECT: usize = 11;
    const STOLEN: &str = "4883bc24f000000000";
    const PAYLOAD: &[u8] = b"synthetic-detour-payload";
    const WRONG: &str = "bb";

    fn put32(b: &mut [u8], at: usize, v: u32) {
        b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }

    /// The synthetic image the TypeScript unit test and the `drm_ntdll` recorder use: 0x637 bytes, not 0x200-aligned.
    fn make_pe() -> Vec<u8> {
        let mut b = vec![0u8; 0x637];
        b[..2].copy_from_slice(b"MZ");
        put32(&mut b, 0x3c, PE as u32);
        put32(&mut b, PE, 0x4550);
        b[PE + 6..PE + 8].copy_from_slice(&(NSECT as u16).to_le_bytes());
        b[PE + 20..PE + 22].copy_from_slice(&0xf0u16.to_le_bytes());
        b[OPT..OPT + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        put32(&mut b, OPT + 36, 0x200);
        put32(&mut b, OPT + 56, 0xae000);
        put32(&mut b, OPT + 60, 0x400);
        b[TBL..TBL + 5].copy_from_slice(b".text");
        put32(&mut b, TBL + 8, 0x1000);
        put32(&mut b, TBL + 12, 0x1000);
        put32(&mut b, TBL + 16, 0x200);
        put32(&mut b, TBL + 20, 0x400);
        for i in 1..NSECT {
            let en = TBL + i * 40;
            put32(&mut b, en + 8, 0x1000);
            put32(&mut b, en + 12, 0x1000 + i as u32 * 0x1000);
        }
        for (i, slot) in b[0x410..0x419].iter_mut().enumerate() {
            *slot = u8::from_str_radix(&STOLEN[i * 2..i * 2 + 2], 16).unwrap();
        }
        b
    }

    /// Runs `apply_ntdll_patch` over `clean` with a row built for it (so the earlier checks pass).
    fn apply(clean: &[u8], patched_sha256: &str) -> NtdllPatchResult {
        let clean_sha = sha256_hex(clean);
        let payload_sha = sha256_hex(PAYLOAD);
        let row = NtdllPatchRow {
            crossover_build: "0.0.0",
            clean_size: clean.len(),
            clean_sha256: &clean_sha,
            hook_rva: 0x1010,
            stolen_bytes: STOLEN,
            section_name: ".npdet",
            section_rva: 0xae000,
            section_virtual_size: 0x1000,
            section_raw_size: 0x1000,
            section_characteristics: 0x6000_0020,
            payload_sha256: &payload_sha,
            patched_sha256,
        };
        apply_ntdll_patch(clean, PAYLOAD, &row)
    }

    #[test]
    fn the_input_is_never_written_and_a_wrong_patched_hash_is_refused() {
        let clean = make_pe();
        let before = clean.clone();
        assert_eq!(
            apply(&clean, WRONG),
            NtdllPatchResult::Refused("patched sha256 differs from pinned value")
        );
        assert_eq!(clean, before);
    }

    #[test]
    fn a_file_alignment_that_would_build_a_huge_image_is_refused_not_allocated() {
        let mut clean = make_pe();
        put32(&mut clean, OPT + 36, 0xffff_ffff);
        assert_eq!(
            apply(&clean, WRONG),
            NtdllPatchResult::Refused(INTERNAL_TOO_LARGE)
        );
    }

    #[test]
    fn a_size_of_image_that_would_overflow_is_refused() {
        let mut clean = make_pe();
        put32(&mut clean, OPT + 56, 0xffff_f000);
        assert_eq!(
            apply(&clean, WRONG),
            NtdllPatchResult::Refused(INTERNAL_RANGE)
        );
    }

    #[test]
    fn every_truncation_and_header_corruption_refuses_without_panicking() {
        let clean = make_pe();
        for cut in 0..clean.len() {
            assert!(matches!(
                apply(&clean[..cut], WRONG),
                NtdllPatchResult::Refused(_)
            ));
        }
        for at in 0..0x200 {
            for value in [0u8, 0xff] {
                let mut bad = clean.clone();
                bad[at] = value;
                // Whatever the corruption, the answer is a refusal (the patched hash is wrong on purpose).
                assert!(matches!(apply(&bad, WRONG), NtdllPatchResult::Refused(_)));
            }
        }
    }
}
