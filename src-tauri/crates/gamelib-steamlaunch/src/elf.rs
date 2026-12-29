//! The libraries an ELF binary needs, for the Steam API answer of a native Linux game (quick 261229-vij).
//!
//! Nothing in the file is trusted: the bytes are third-party and possibly hostile. Every read goes through
//! [`Files::read_range`] with a length this module chose and bounded, every offset is computed with checked
//! arithmetic, and nothing panics: anything that does not parse is `None` / [`Links::Unreadable`], which the
//! verdict treats as "unknown". The bounds are [`MAX_PROGRAM_HEADERS`], [`MAX_DYNAMIC_BYTES`], [`MAX_NEEDED`]
//! and [`MAX_NAME_BYTES`].
//!
//! Little-endian files only, 32-bit or 64-bit. It reads only; nothing here writes, copies or replaces a
//! steam_api file (DRM boundary).

use std::path::Path;

use crate::macho::Links;
use crate::ports::Files;

/// The most program headers a binary may declare.
pub const MAX_PROGRAM_HEADERS: u64 = 128;
/// The largest dynamic segment read (1 MiB).
pub const MAX_DYNAMIC_BYTES: u64 = 1024 * 1024;
/// The most needed libraries read.
pub const MAX_NEEDED: usize = 1024;
/// The read bound of one needed library's name, its end included.
pub const MAX_NAME_BYTES: u64 = 256;

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const DT_NULL: u64 = 0;
const DT_NEEDED: u64 = 1;
const DT_STRTAB: u64 = 5;

/// Where the fields sit in one class of file.
struct Layout {
    /// A word of the class: 4 or 8 bytes.
    word: usize,
    header: u64,
    phoff: usize,
    phentsize: usize,
    phnum: usize,
    program_header: u64,
    offset: usize,
    vaddr: usize,
    filesz: usize,
}

const ELF32: Layout = Layout {
    word: 4,
    header: 52,
    phoff: 28,
    phentsize: 42,
    phnum: 44,
    program_header: 32,
    offset: 4,
    vaddr: 8,
    filesz: 16,
};

const ELF64: Layout = Layout {
    word: 8,
    header: 64,
    phoff: 32,
    phentsize: 54,
    phnum: 56,
    program_header: 56,
    offset: 8,
    vaddr: 16,
    filesz: 32,
};

/// The little-endian number of `len` bytes (at most 8) at `at`.
fn number(bytes: &[u8], at: usize, len: usize) -> Option<u64> {
    let field = bytes.get(at..at.checked_add(len)?)?;
    Some(
        field
            .iter()
            .rev()
            .fold(0u64, |value, &byte| (value << 8) | u64::from(byte)),
    )
}

/// Exactly `len` bytes from `offset`, or `None` (a short read, a read error).
fn read_exact(files: &dyn Files, path: &Path, offset: u64, len: u64) -> Option<Vec<u8>> {
    let bytes = files.read_range(path, offset, len).ok()?;
    (bytes.len() as u64 == len).then_some(bytes)
}

/// One loadable segment: the file bytes `offset..offset + filesz` are mapped at `vaddr`.
struct Segment {
    offset: u64,
    vaddr: u64,
    filesz: u64,
}

/// The names of the libraries the binary at `path` needs (`DT_NEEDED`), in the file's order: empty for a
/// binary with no dynamic segment (a static one), `None` when the bytes do not parse as a little-endian ELF
/// within the bounds.
pub fn needed_libraries(files: &dyn Files, path: &Path) -> Option<Vec<String>> {
    let ident = read_exact(files, path, 0, 16)?;
    if !ident.starts_with(b"\x7fELF") || ident.get(5) != Some(&1) {
        return None;
    }
    let layout = match ident.get(4)? {
        1 => ELF32,
        2 => ELF64,
        _ => return None,
    };
    let header = read_exact(files, path, 0, layout.header)?;
    let phoff = number(&header, layout.phoff, layout.word)?;
    let phentsize = number(&header, layout.phentsize, 2)?;
    let phnum = number(&header, layout.phnum, 2)?;
    if phentsize != layout.program_header || phnum == 0 || phnum > MAX_PROGRAM_HEADERS {
        return None;
    }
    let table = read_exact(files, path, phoff, phnum * phentsize)?;

    let mut loads = Vec::new();
    let mut dynamic = None;
    for entry in table.chunks_exact(layout.program_header as usize) {
        let kind = number(entry, 0, 4)?;
        let segment = Segment {
            offset: number(entry, layout.offset, layout.word)?,
            vaddr: number(entry, layout.vaddr, layout.word)?,
            filesz: number(entry, layout.filesz, layout.word)?,
        };
        if kind == u64::from(PT_LOAD) {
            loads.push(segment);
        } else if kind == u64::from(PT_DYNAMIC) && dynamic.is_none() {
            dynamic = Some(segment);
        }
    }
    let Some(dynamic) = dynamic else {
        return Some(Vec::new());
    };
    if dynamic.filesz > MAX_DYNAMIC_BYTES {
        return None;
    }
    let entries = read_exact(files, path, dynamic.offset, dynamic.filesz)?;

    let mut needed = Vec::new();
    let mut strtab = None;
    for entry in entries.chunks_exact(layout.word * 2) {
        let tag = number(entry, 0, layout.word)?;
        let value = number(entry, layout.word, layout.word)?;
        match tag {
            DT_NULL => break,
            DT_NEEDED => {
                if needed.len() == MAX_NEEDED {
                    return None;
                }
                needed.push(value);
            }
            DT_STRTAB => strtab = Some(value),
            _ => {}
        }
    }
    if needed.is_empty() {
        return Some(Vec::new());
    }

    // The string table is named by its address; a loadable segment says where that is in the file.
    let strtab = strtab?;
    let strtab = loads.iter().find_map(|load| {
        let into = strtab.checked_sub(load.vaddr)?;
        (into < load.filesz)
            .then(|| load.offset.checked_add(into))
            .flatten()
    })?;
    needed
        .into_iter()
        .map(|name| {
            let at = strtab.checked_add(name)?;
            let bytes = files.read_range(path, at, MAX_NAME_BYTES).ok()?;
            let end = bytes.iter().position(|&byte| byte == 0)?;
            Some(String::from_utf8_lossy(bytes.get(..end)?).into_owned())
        })
        .collect()
}

/// Whether the binary at `path` needs a library whose file name starts with `libsteam_api.so`.
pub fn links_steam_api(files: &dyn Files, path: &Path) -> Links {
    match needed_libraries(files, path) {
        None => Links::Unreadable,
        Some(names) => {
            let links = names.iter().any(|name| {
                let base = name.rsplit('/').next().unwrap_or(name);
                base.starts_with("libsteam_api.so")
            });
            if links {
                Links::Links
            } else {
                Links::Clean
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::ports::FileStat;

    /// One file held in memory, which notes the length of every ranged read.
    struct Memory {
        bytes: Vec<u8>,
        reads: Mutex<Vec<u64>>,
    }

    impl Files for Memory {
        fn stat(&self, _: &Path) -> Option<FileStat> {
            None
        }
        fn read(&self, _: &Path, _: u64) -> Result<Vec<u8>, String> {
            Err("a whole read".to_string())
        }
        fn read_range(&self, _: &Path, offset: u64, len: u64) -> Result<Vec<u8>, String> {
            self.reads.lock().unwrap().push(len);
            let size = self.bytes.len() as u64;
            let from = offset.min(size) as usize;
            let to = offset.saturating_add(len).min(size) as usize;
            Ok(self.bytes[from..to].to_vec())
        }
        fn list_dir(&self, _: &Path, _: usize) -> Result<Vec<String>, String> {
            Err("a listing".to_string())
        }
    }

    const BASE: u64 = 0x40_0000;

    fn put(bytes: &mut [u8], at: usize, len: usize, value: u64) {
        bytes[at..at + len].copy_from_slice(&value.to_le_bytes()[..len]);
    }

    /// A little-endian ELF of `layout`: a header, a loadable segment over the whole file mapped at [`BASE`], a
    /// dynamic segment (none when `needed` is `None`) and its string table.
    fn build(layout: &Layout, needed: Option<&[&str]>) -> Vec<u8> {
        let header = layout.header as usize;
        let entry = layout.program_header as usize;
        let word = layout.word;
        let count = if needed.is_some() { 2 } else { 1 };
        let names = needed.unwrap_or_default();
        let dynamic_at = header + count * entry;
        let dynamic_len = (names.len() + 2) * word * 2;
        let strtab_at = dynamic_at + dynamic_len;
        let mut strtab = vec![0u8];
        let mut offsets = Vec::new();
        for name in names {
            offsets.push(strtab.len() as u64);
            strtab.extend_from_slice(name.as_bytes());
            strtab.push(0);
        }
        let mut out = vec![0u8; strtab_at];
        out.extend_from_slice(&strtab);
        let size = out.len() as u64;

        out[..4].copy_from_slice(b"\x7fELF");
        out[4] = if word == 4 { 1 } else { 2 };
        out[5] = 1;
        put(&mut out, layout.phoff, word, header as u64);
        put(&mut out, layout.phentsize, 2, layout.program_header);
        put(&mut out, layout.phnum, 2, count as u64);

        put(&mut out, header, 4, u64::from(PT_LOAD));
        put(&mut out, header + layout.offset, word, 0);
        put(&mut out, header + layout.vaddr, word, BASE);
        put(&mut out, header + layout.filesz, word, size);
        if needed.is_some() {
            let at = header + entry;
            put(&mut out, at, 4, u64::from(PT_DYNAMIC));
            put(&mut out, at + layout.offset, word, dynamic_at as u64);
            put(&mut out, at + layout.vaddr, word, BASE + dynamic_at as u64);
            put(&mut out, at + layout.filesz, word, dynamic_len as u64);
            let mut tags: Vec<(u64, u64)> = offsets.iter().map(|&o| (DT_NEEDED, o)).collect();
            tags.push((DT_STRTAB, BASE + strtab_at as u64));
            tags.push((DT_NULL, 0));
            for (i, (tag, value)) in tags.into_iter().enumerate() {
                let at = dynamic_at + i * word * 2;
                put(&mut out, at, word, tag);
                put(&mut out, at + word, word, value);
            }
        }
        out
    }

    /// The answer over `bytes`, and the longest read it took.
    fn links(bytes: Vec<u8>) -> (Links, u64) {
        let files = Memory {
            bytes,
            reads: Mutex::new(Vec::new()),
        };
        let links = links_steam_api(&files, Path::new("/game"));
        let longest = files.reads.lock().unwrap().iter().copied().max();
        (links, longest.unwrap_or(0))
    }

    #[test]
    fn a_binary_that_needs_the_steam_api_links_it() {
        for layout in [&ELF32, &ELF64] {
            let bytes = build(layout, Some(&["libc.so.6", "libsteam_api.so"]));
            assert_eq!(links(bytes).0, Links::Links, "{}", layout.word);
        }
    }

    #[test]
    fn a_binary_that_needs_other_libraries_or_none_is_clean() {
        for layout in [&ELF32, &ELF64] {
            let dynamic = build(layout, Some(&["libc.so.6"]));
            assert_eq!(links(dynamic).0, Links::Clean);
            let fixed = build(layout, None);
            assert_eq!(links(fixed).0, Links::Clean);
        }
    }

    #[test]
    fn bytes_that_do_not_parse_are_unreadable_within_the_bounds() {
        let good = build(&ELF64, Some(&["libsteam_api.so"]));
        let header = ELF64.header as usize;
        let dynamic_header = header + ELF64.program_header as usize;
        let patched = |at: usize, len: usize, value: u64| {
            let mut bytes = good.clone();
            put(&mut bytes, at, len, value);
            bytes
        };
        // The dynamic segment's first entry is the needed one: its value is the second word.
        let needed_value = header + 2 * ELF64.program_header as usize + ELF64.word;
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("a script", b"#!/bin/sh\nexec ./game\n".to_vec()),
            ("an empty file", Vec::new()),
            ("big-endian", patched(5, 1, 2)),
            ("a truncated header", good[..40].to_vec()),
            ("a table past the end", patched(ELF64.phoff, 8, 1 << 40)),
            (
                "a table at the last offset",
                patched(ELF64.phoff, 8, u64::MAX),
            ),
            (
                "too many program headers",
                patched(ELF64.phnum, 2, MAX_PROGRAM_HEADERS + 1),
            ),
            ("a wrong entry size", patched(ELF64.phentsize, 2, 32)),
            (
                "a name offset that overflows",
                patched(needed_value, 8, u64::MAX),
            ),
            (
                "a dynamic segment over the bound",
                patched(dynamic_header + ELF64.filesz, 8, MAX_DYNAMIC_BYTES + 1),
            ),
            (
                "a dynamic segment past the end",
                patched(dynamic_header + ELF64.offset, 8, u64::MAX),
            ),
        ];
        for (what, bytes) in cases {
            let (answer, longest) = links(bytes);
            assert_eq!(answer, Links::Unreadable, "{what}");
            assert!(longest <= MAX_NAME_BYTES, "{what}: read {longest} bytes");
        }
    }
}
