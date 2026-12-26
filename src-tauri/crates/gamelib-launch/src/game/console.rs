//! Whether a Windows game needs a console window (quick 261227-czv, 99-UAT item 57).
//!
//! gogdl, legendary and nile are console programs, and so is the PowerShell that wraps every Windows run, so a game launch
//! showed their console beside the game, and closing it ended the launch. They start without one now. A console program
//! started from there inherits the missing window (measured with gogdl, 2026-12-27), so a game that is itself a console
//! program keeps the launch's console: it is the game's own window. `DETACHED_PROCESS` is no way round this: each store
//! CLI starts a second process of its own, which then opens a console window.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// The PE subsystem of a console program (`IMAGE_SUBSYSTEM_WINDOWS_CUI`).
const SUBSYSTEM_CONSOLE: u16 = 3;

/// What a program ends with when its console window is closed or gets Ctrl+C (`STATUS_CONTROL_C_EXIT`, `0xC000013A`).
/// No unix exit code has this value.
pub(crate) const CONSOLE_CLOSED_EXIT: i32 = 0xC000_013A_u32 as i32;

/// Whether `program` shows its output in a console window: a batch file, or an executable built for the console subsystem.
/// `false` for anything that cannot be read as one, because nearly every game is a GUI program.
pub(crate) fn needs_console(program: &Path) -> bool {
    let is_batch = program
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("bat") || e.eq_ignore_ascii_case("cmd"));
    is_batch || pe_subsystem(program).is_ok_and(|subsystem| subsystem == Some(SUBSYSTEM_CONSOLE))
}

/// The subsystem field of a PE file's optional header (same offset in PE32 and PE32+), `None` when it is no PE file.
fn pe_subsystem(program: &Path) -> io::Result<Option<u16>> {
    // A pipe or a device would block the read.
    if !std::fs::metadata(program)?.is_file() {
        return Ok(None);
    }
    let mut file = File::open(program)?;
    let mut dos = [0u8; 64];
    file.read_exact(&mut dos)?;
    if !dos.starts_with(b"MZ") {
        return Ok(None);
    }
    let pe_offset = u32::from_le_bytes([dos[60], dos[61], dos[62], dos[63]]);
    file.seek(SeekFrom::Start(u64::from(pe_offset)))?;
    // The signature (4), the file header (20) and the optional header up to and with `Subsystem` (68 + 2).
    let mut pe = [0u8; 94];
    file.read_exact(&mut pe)?;
    if !pe.starts_with(b"PE\0\0") {
        return Ok(None);
    }
    Ok(Some(u16::from_le_bytes([pe[92], pe[93]])))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pe(subsystem: u16) -> Vec<u8> {
        let mut bytes = vec![0u8; 0x80 + 94];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[60] = 0x80;
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x80 + 92..].copy_from_slice(&subsystem.to_le_bytes());
        bytes
    }

    #[test]
    fn only_a_console_program_or_a_batch_file_needs_a_console() {
        let dir = tempfile::tempdir().unwrap();
        let check = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            needs_console(&path)
        };
        assert!(check("console.exe", &pe(3)));
        assert!(!check("gui.exe", &pe(2)));
        assert!(!check("cut.exe", &pe(3)[..100]));
        assert!(!check("text.exe", b"not a program"));
        assert!(!check("empty.exe", b""));
        assert!(check("start.BAT", b""));
        assert!(!needs_console(&dir.path().join("missing.exe")));
        assert!(!needs_console(dir.path()));
    }

    #[cfg(windows)]
    #[test]
    fn real_windows_programs_are_told_apart() {
        let root = std::env::var("SystemRoot").unwrap();
        assert!(needs_console(&Path::new(&root).join(r"System32\cmd.exe")));
        assert!(!needs_console(&Path::new(&root).join("explorer.exe")));
    }
}
