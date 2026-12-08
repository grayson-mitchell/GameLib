//! The original-file rules of the Steam bridge (95-08), ported from `shimOriginals.ts`.
//!
//! This first cut holds what the walks need: the shim marker test and the backup suffix. The backup,
//! fingerprint, restore and probe rules follow in the same file.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

/// The 32-bit shim's file name inside a game folder.
pub const BRIDGE_SHIM_FILENAME: &str = "steam_api.dll";
/// The 64-bit shim's file name inside a game folder.
pub const BRIDGE_SHIM64_FILENAME: &str = "steam_api64.dll";

/// quick 261024-j4l: the game-original dll is copied here before the shim overwrites it, so the guard can
/// restore it. Both walks exclude the backup by construction (exact-name dll match; `.exe`/`.dll`-only
/// importer walk).
pub const ORIGINAL_BACKUP_SUFFIX: &str = ".gamelib-orig";

/// The native generator's marker string (`meta/gen_vtables.ts`, `g_gamelib_shim_marker`). Matched as a
/// substring so a version suffix like `/2` never breaks the match on a future bump.
const GAMELIB_SHIM_MARKER: &[u8] = b"GameLibSteamBridgeShim";
/// The ASCII loopback address the shim's helper-socket connect call embeds literally. A game's own
/// depot-shipped dll has no reason to contain it.
const GAMELIB_SHIM_LOOPBACK_MARKER: &[u8] = b"127.0.0.1";

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// `isGameLibShimBytes` (Phase 51 Plan 07): true iff `buf` is a GameLib-produced bridge shim (the current
/// or an older release) rather than a game's own `steam_api(64).dll`: either marker alone is enough. The
/// markers are ASCII; a UTF-16 spelling is not a match.
pub fn is_gamelib_shim_bytes(buf: &[u8]) -> bool {
    contains(buf, GAMELIB_SHIM_MARKER) || contains(buf, GAMELIB_SHIM_LOOPBACK_MARKER)
}

/// [`is_gamelib_shim_bytes`] over a file, read in chunks with the overlap a marker split across two
/// chunks needs, so a file of any size is never held whole. An `Err` is a file that cannot be read.
pub fn is_gamelib_shim_file(path: &Path) -> io::Result<bool> {
    const CHUNK: usize = 64 * 1024;
    let overlap = GAMELIB_SHIM_MARKER
        .len()
        .max(GAMELIB_SHIM_LOOPBACK_MARKER.len())
        - 1;
    let mut file = File::open(path)?;
    let mut window: Vec<u8> = Vec::with_capacity(CHUNK + overlap);
    let mut chunk = vec![0u8; CHUNK];
    loop {
        let n = file.read(&mut chunk)?;
        if n == 0 {
            return Ok(false);
        }
        window.extend_from_slice(&chunk[..n]);
        if is_gamelib_shim_bytes(&window) {
            return Ok(true);
        }
        let keep_from = window.len().saturating_sub(overlap);
        window.drain(..keep_from);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn either_marker_alone_marks_a_shim() {
        assert!(is_gamelib_shim_bytes(b"MZ GameLibSteamBridgeShim/2"));
        assert!(is_gamelib_shim_bytes(b"MZ connect 127.0.0.1 port"));
        assert!(!is_gamelib_shim_bytes(b"MZ 127.0.0.2 and 127,0,0,1"));
        assert!(!is_gamelib_shim_bytes(b"MZ gamelibsteambridgeshim"));
        assert!(!is_gamelib_shim_bytes(b""));
    }

    #[test]
    fn a_marker_split_across_two_chunks_is_still_found() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("big.dll");
        let mut bytes = vec![b'x'; 64 * 1024 - 5];
        bytes.extend_from_slice(b"GameLibSteamBridgeShim");
        bytes.extend(std::iter::repeat_n(b'y', 100_000));
        std::fs::write(&path, &bytes).expect("write");
        assert!(is_gamelib_shim_file(&path).expect("read"));
        std::fs::write(&path, vec![b'x'; 200_000]).expect("write");
        assert!(!is_gamelib_shim_file(&path).expect("read"));
        assert!(is_gamelib_shim_file(&dir.path().join("missing")).is_err());
    }
}
