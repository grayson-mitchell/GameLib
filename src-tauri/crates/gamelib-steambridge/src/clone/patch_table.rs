//! The pinned ntdll patch rows (`ntdllPatchTable.ts`, Phase 56 plan 06), and with them the CrossOver allowlist (D-08).
//!
//! A CrossOver build yields a row only when both the build and the clean `ntdll.dll` sha256 match a row in
//! [`NTDLL_PATCH_ROWS`]; an unlisted build, or a listed build whose ntdll hashes to anything else, yields `None` and
//! nothing is patched. A build missing from the table fails closed: the caller (the DRM runner's setup, 97.1-04, and
//! the launch seam, 97.1-09) answers `unsupported-crossover` and never reaches
//! [`apply_ntdll_patch`](super::ntdll_patch::apply_ntdll_patch). Supporting another CrossOver build is a deliberate
//! edit to [`NTDLL_PATCH_ROWS`] (a measured row, with its detour payload built for that build) and never a runtime
//! decision (D-08).
//!
//! The TypeScript `findNtdllPatchRow` checks the build and the clean sha256 itself, so there is no split between a
//! lookup and a caller-side hash check: [`find_ntdll_patch_row`] takes both, as it does.
//!
//! Values equal 56-03's `DETOUR_BUILD_ROWS` for the same build.

/// One build's patch: where the hook goes, the bytes it steals, the section it adds, and the hashes that pin the input
/// and the output.
///
/// The lifetime lets the pinned table hold `'static` text while a replay builds the same shape over a recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NtdllPatchRow<'a> {
    /// The CrossOver `CFBundleVersion` the row is for.
    pub crossover_build: &'a str,
    /// The clean `ntdll.dll`'s size in bytes.
    pub clean_size: usize,
    /// The clean `ntdll.dll`'s sha256, lowercase hex.
    pub clean_sha256: &'a str,
    /// The RVA of the hook site.
    pub hook_rva: u32,
    /// Hex of the bytes stolen from the hook site (nine bytes, lowercase).
    pub stolen_bytes: &'a str,
    /// The added section's name (at most eight bytes are written).
    pub section_name: &'a str,
    pub section_rva: u32,
    pub section_virtual_size: u32,
    pub section_raw_size: u32,
    pub section_characteristics: u32,
    /// The detour payload's sha256, lowercase hex.
    pub payload_sha256: &'a str,
    /// The patched `ntdll.dll`'s sha256, lowercase hex.
    pub patched_sha256: &'a str,
}

/// The pinned rows, one per supported CrossOver build. Also the allowlist (D-08): a build not named here is not
/// supported.
pub const NTDLL_PATCH_ROWS: &[NtdllPatchRow<'static>] = &[NtdllPatchRow {
    crossover_build: "26.3.0.39832",
    clean_size: 685_648,
    clean_sha256: "6dff64c00793ce92124f1316985c63783f539f26b392975c70f57637458d2387",
    hook_rva: 0x44972,
    stolen_bytes: "4883bc24f000000000",
    section_name: ".npdet",
    section_rva: 0xae000,
    section_virtual_size: 0x1000,
    section_raw_size: 0x1000,
    section_characteristics: 0x6000_0020,
    payload_sha256: "e35b834408599c45f30b23a6d2bf38acfa5c3df4d15206617c471e23a4a01bfb",
    patched_sha256: "c0e21a9a5250f0a97c08d3c3e1798566255387213e2553b1e555264fb9ded97e",
}];

/// The row for `build` when its clean ntdll hashes to `clean_sha256`, otherwise `None` (D-08). Both comparisons are
/// exact: a build string is not trimmed or case-folded, and the hash is the lowercase hex the table holds.
#[must_use]
pub fn find_ntdll_patch_row(
    build: &str,
    clean_sha256: &str,
) -> Option<&'static NtdllPatchRow<'static>> {
    NTDLL_PATCH_ROWS
        .iter()
        .find(|row| row.crossover_build == build && row.clean_sha256 == clean_sha256)
}

/// The CrossOver builds the table supports, sorted.
#[must_use]
pub fn supported_crossover_builds() -> Vec<&'static str> {
    let mut builds: Vec<&'static str> = NTDLL_PATCH_ROWS
        .iter()
        .map(|row| row.crossover_build)
        .collect();
    builds.sort_unstable();
    builds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pinned_row_is_found_only_for_its_build_and_clean_hash() {
        let row = &NTDLL_PATCH_ROWS[0];
        assert_eq!(
            find_ntdll_patch_row(row.crossover_build, row.clean_sha256),
            Some(row)
        );
        assert_eq!(
            find_ntdll_patch_row(row.crossover_build, &"ab".repeat(32)),
            None
        );
        assert_eq!(find_ntdll_patch_row("26.4.0.1", row.clean_sha256), None);
        assert_eq!(find_ntdll_patch_row("", row.clean_sha256), None);
        assert_eq!(find_ntdll_patch_row("constructor", row.clean_sha256), None);
    }

    #[test]
    fn the_supported_builds_are_the_table_sorted_and_unique() {
        let builds = supported_crossover_builds();
        assert_eq!(builds, vec!["26.3.0.39832"]);
        assert_eq!(builds.len(), NTDLL_PATCH_ROWS.len());
    }

    #[test]
    fn the_pinned_hashes_are_lowercase_sha256_hex() {
        for row in NTDLL_PATCH_ROWS {
            for hash in [row.clean_sha256, row.payload_sha256, row.patched_sha256] {
                assert_eq!(hash.len(), 64);
                assert!(hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
            }
            assert_eq!(row.stolen_bytes.len(), 18);
        }
    }
}
