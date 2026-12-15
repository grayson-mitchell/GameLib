//! Steamworks interface-version strings out of a game binary (`SteamUser016`,
//! `STEAMAPPS_INTERFACE_VERSION004`), ported from interfaceVersions.ts: the byte parsing and the
//! chunked file readers. The coverage logic that resolves a version per accessor is not here.
//!
//! The bytes are third-party and hostile, so every read is bounded (T-51-07, T-95-07): 1 MiB
//! chunks, a 96-byte overlap (192 for the UTF-16 reader) so a token straddling a chunk boundary is
//! scanned whole, and a 512 MiB cap on the file. An unreadable or oversized file is a result.
//!
//! The TS matches `/(Steam[A-Za-z]{2,40}0\d{2}|STEAM[A-Z]{2,40}_INTERFACE_(?:VERSION_?|V)0\d{2})/g`
//! over the bytes read as latin1. A hand matcher stands in for the regex crate (no new dependency).
//! The letter classes never contain `0` or `_`, so the run after the literal prefix has exactly one
//! way to end (the whole run), and the `{2,40}` bound is a plain length test on that run.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Bytes read per chunk.
pub const CHUNK_SIZE: usize = 1024 * 1024;
/// Tail of the previous chunk carried into the next ASCII scan (the longest token is under 96).
pub const OVERLAP_BYTES: usize = 96;
/// The UTF-16 carry: even, so it keeps code-unit alignment relative to the chunk.
pub const MANAGED_OVERLAP_BYTES: usize = 192;
/// The file-size cap (T-51-07).
pub const DEFAULT_MAX_BYTES: u64 = 512 * 1024 * 1024;

/// Why `read_interface_version_strings` gave no versions. The TS carries the OS error text and the
/// path in a message; the kind and the cap numbers are what callers and the vectors can rely on.
#[derive(Debug)]
pub enum ReadError {
    /// `stat` failed (a missing path included).
    Stat(std::io::Error),
    /// The file is larger than the cap.
    Cap { size: u64, max: u64 },
    /// `open` failed.
    Open(std::io::Error),
    /// A read failed part-way.
    Read(std::io::Error),
}

fn is_alpha(c: u32) -> bool {
    (0x41..=0x5a).contains(&c) || (0x61..=0x7a).contains(&c)
}

fn is_upper(c: u32) -> bool {
    (0x41..=0x5a).contains(&c)
}

fn is_digit(c: u32) -> bool {
    (0x30..=0x39).contains(&c)
}

/// The code units of the text being scanned, however they were decoded.
struct Text<'a> {
    len: usize,
    at: &'a dyn Fn(usize) -> u32,
}

impl Text<'_> {
    fn is(&self, pos: usize, literal: &str) -> bool {
        literal
            .bytes()
            .enumerate()
            .all(|(k, b)| pos + k < self.len && (self.at)(pos + k) == u32::from(b))
    }

    fn at(&self, pos: usize) -> Option<u32> {
        (pos < self.len).then(|| (self.at)(pos))
    }

    /// `0\d{2}` at `pos`.
    fn zero_digit_digit(&self, pos: usize) -> bool {
        self.at(pos) == Some(0x30)
            && self.at(pos + 1).is_some_and(is_digit)
            && self.at(pos + 2).is_some_and(is_digit)
    }

    /// The length of the run of `class` characters starting at `pos`, counted up to 41.
    fn run(&self, pos: usize, class: fn(u32) -> bool) -> usize {
        let mut n = 0;
        while n < 41 && self.at(pos + n).is_some_and(class) {
            n += 1;
        }
        n
    }

    /// The length of the token starting at `i`, if one does.
    fn token_at(&self, i: usize) -> Option<usize> {
        if self.is(i, "Steam") {
            let n = self.run(i + 5, is_alpha);
            if (2..=40).contains(&n) && self.zero_digit_digit(i + 5 + n) {
                return Some(5 + n + 3);
            }
            return None;
        }
        if self.is(i, "STEAM") {
            let n = self.run(i + 5, is_upper);
            if !(2..=40).contains(&n) {
                return None;
            }
            let mut p = i + 5 + n;
            if !self.is(p, "_INTERFACE_") {
                return None;
            }
            p += "_INTERFACE_".len();
            if self.is(p, "VERSION") {
                let mut q = p + "VERSION".len();
                if self.at(q) == Some(0x5f) {
                    q += 1;
                }
                if self.zero_digit_digit(q) {
                    return Some(q + 3 - i);
                }
                return None;
            }
            if self.is(p, "V") && self.zero_digit_digit(p + 1) {
                return Some(p + 1 + 3 - i);
            }
        }
        None
    }

    /// Every token, leftmost and non-overlapping like `String.prototype.matchAll`, into `found`.
    fn collect(&self, found: &mut BTreeSet<String>) {
        let mut i = 0;
        while i < self.len {
            match self.token_at(i) {
                Some(n) => {
                    let text: String = (i..i + n)
                        .filter_map(|k| char::from_u32((self.at)(k)))
                        .collect();
                    found.insert(text);
                    i += n;
                }
                None => i += 1,
            }
        }
    }
}

/// Every interface-version-shaped string in `bytes` (read as latin1), deduped and sorted.
pub fn parse_interface_version_strings(bytes: &[u8]) -> Vec<String> {
    let at = |i: usize| u32::from(bytes[i]);
    let text = Text {
        len: bytes.len(),
        at: &at,
    };
    let mut found = BTreeSet::new();
    text.collect(&mut found);
    found.into_iter().collect()
}

/// The UTF-16LE variant, decoded at both byte parities (Node drops an odd trailing byte).
pub fn parse_interface_version_strings_utf16(bytes: &[u8]) -> Vec<String> {
    let mut found = BTreeSet::new();
    for start in [0usize, 1] {
        let tail = bytes.get(start..).unwrap_or(&[]);
        let units: Vec<u32> = tail
            .chunks_exact(2)
            .map(|p| u32::from(u16::from_le_bytes([p[0], p[1]])))
            .collect();
        let at = |i: usize| units[i];
        Text {
            len: units.len(),
            at: &at,
        }
        .collect(&mut found);
    }
    found.into_iter().collect()
}

/// Reads `path` in chunks, parsing each with `parse` over the previous chunk's `overlap` tail.
fn scan_file(
    path: &Path,
    max_bytes: u64,
    overlap: usize,
    parse: fn(&[u8]) -> Vec<String>,
) -> Result<Vec<String>, ReadError> {
    let size = std::fs::metadata(path).map_err(ReadError::Stat)?.len();
    if size > max_bytes {
        return Err(ReadError::Cap {
            size,
            max: max_bytes,
        });
    }
    let mut file = File::open(path).map_err(ReadError::Open)?;
    let mut found = BTreeSet::new();
    let mut position: u64 = 0;
    let mut carry: Vec<u8> = Vec::new();
    let mut chunk = vec![0u8; CHUNK_SIZE];
    while position < size {
        let to_read = usize::try_from(size - position).map_or(CHUNK_SIZE, |r| r.min(CHUNK_SIZE));
        let n = match file.read(&mut chunk[..to_read]) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(ReadError::Read(e)),
        };
        if n == 0 {
            break;
        }
        let mut combined = std::mem::take(&mut carry);
        combined.extend_from_slice(&chunk[..n]);
        found.extend(parse(&combined));
        carry = combined[combined.len().saturating_sub(overlap)..].to_vec();
        position += n as u64;
    }
    Ok(found.into_iter().collect())
}

/// Every interface-version string of a binary (a game's original `steam_api(64).dll` or exe),
/// deduped and sorted, read in bounded chunks. A file over `max_bytes` (the TS default is
/// `DEFAULT_MAX_BYTES`) and any stat, open or read failure is an `Err`, never a panic.
pub fn read_interface_version_strings(
    path: &Path,
    max_bytes: u64,
) -> Result<Vec<String>, ReadError> {
    scan_file(
        path,
        max_bytes,
        OVERLAP_BYTES,
        parse_interface_version_strings,
    )
}

/// The managed-assembly variant: the UTF-16LE scan, chunked the same way. An unreadable or
/// oversized file reads as no versions.
pub fn read_managed_interface_version_strings(path: &Path, max_bytes: u64) -> Vec<String> {
    scan_file(
        path,
        max_bytes,
        MANAGED_OVERLAP_BYTES,
        parse_interface_version_strings_utf16,
    )
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_both_shapes_deduped_and_sorted() {
        let mut bytes = vec![0u8, 1, 0xff];
        bytes.extend_from_slice(b"SteamUser016\0STEAMAPPS_INTERFACE_VERSION004\0SteamUser016");
        assert_eq!(
            parse_interface_version_strings(&bytes),
            vec!["STEAMAPPS_INTERFACE_VERSION004", "SteamUser016"]
        );
    }

    #[test]
    fn run_length_bounds() {
        let ok = format!("Steam{}012", "A".repeat(40));
        let too_long = format!("Steam{}012", "A".repeat(41));
        assert_eq!(parse_interface_version_strings(ok.as_bytes()), vec![ok]);
        assert!(parse_interface_version_strings(too_long.as_bytes()).is_empty());
        assert!(parse_interface_version_strings(b"SteamA012").is_empty());
    }

    #[test]
    fn utf16_both_parities_and_odd_tail() {
        let mut bytes = vec![7u8];
        bytes.extend("SteamFriends015".encode_utf16().flat_map(u16::to_le_bytes));
        bytes.push(0x30);
        assert_eq!(
            parse_interface_version_strings_utf16(&bytes),
            vec!["SteamFriends015"]
        );
    }

    #[test]
    fn missing_file_is_an_error_not_a_panic() {
        let dir = tempfile::tempdir().unwrap();
        let err = read_interface_version_strings(&dir.path().join("nope"), DEFAULT_MAX_BYTES)
            .unwrap_err();
        assert!(matches!(err, ReadError::Stat(_)));
        assert!(read_managed_interface_version_strings(&dir.path().join("nope"), 10).is_empty());
    }
}
