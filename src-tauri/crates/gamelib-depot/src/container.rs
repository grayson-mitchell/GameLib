//! Byte-level transforms: Steam AES, filename decrypt, chunk containers (VZ / VSZa / PK), the
//! manifest wrapper and the size-then-SHA1 chunk gate. Ports `depot/crypto.ts`,
//! `depot/chunkDecode.ts` and steam-user's `CdnCompression.unzip`. Owner: 73-02.
//!
//! All input is untrusted network data: every slice index is checked, every decoder writes through
//! a bounded sink, and a declared size is compared against the trusted size before any allocation.

use aes::cipher::block_padding::NoPadding;
use aes::cipher::{BlockCipherDecrypt, BlockModeDecrypt, KeyInit, KeyIvInit};
use sha1::{Digest, Sha1};
use std::io::{self, Read, Write};

/// Mirrors TS `RAW_BODY_PREVIEW_BYTES`; the only bytes ever placed in a `DecodeError` detail.
pub const RAW_BODY_PREVIEW_BYTES: usize = 16;
/// Largest manifest (decoded) we accept.
pub const MAX_MANIFEST_BYTES: u64 = 256 * 1024 * 1024;

/// Which container a chunk used (feeds `Outcome.stats.containers`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerKind {
    Vz,
    Vsza,
    Pk,
}

/// `code` is one of the five TS `DECODE_STAGE_ERROR_CODES`. `detail` holds lengths and magic
/// bytes only, never key material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError {
    pub code: &'static str,
    pub detail: String,
}

impl DecodeError {
    fn new(code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }
    fn failed(detail: impl Into<String>) -> Self {
        Self::new("decode_failed", detail)
    }
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

impl std::error::Error for DecodeError {}

fn hex_preview(buf: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut s = String::new();
    for b in buf.iter().take(RAW_BODY_PREVIEW_BYTES) {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// Steam's symmetric decrypt. First 16 bytes are the IV, AES-256-ECB encrypted under `key`; the
/// remainder is AES-256-CBC under that IV. PKCS7 is stripped leniently exactly as `crypto.ts`:
/// when the padding is invalid the plaintext is returned UNSTRIPPED, not as an error.
pub fn steam_decrypt(enc: &[u8], key: &[u8; 32]) -> Result<Vec<u8>, DecodeError> {
    if enc.len() < 32 {
        return Err(DecodeError::failed(format!(
            "ciphertext too short: {} bytes",
            enc.len()
        )));
    }
    let cipher = aes::Aes256::new(key.into());
    let mut iv = [0u8; 16];
    iv.copy_from_slice(&enc[..16]);
    cipher.decrypt_block((&mut iv).into());

    let mut plain = enc[16..].to_vec();
    cbc::Decryptor::<aes::Aes256>::new(key.into(), (&iv).into())
        .decrypt_padded::<NoPadding>(&mut plain)
        .map_err(|_| {
            DecodeError::failed(format!("ciphertext body not block aligned: {}", enc.len()))
        })?;

    let pad = plain.last().copied().unwrap_or(0) as usize;
    let pad_ok = (1..=16).contains(&pad)
        && pad <= plain.len()
        && plain[plain.len() - pad..]
            .iter()
            .all(|&b| b as usize == pad);
    if pad_ok {
        plain.truncate(plain.len() - pad);
    }
    Ok(plain)
}

/// Standard-alphabet base64 decode with Node's leniency: whitespace is skipped, url-safe
/// characters are accepted, padding is optional and decoding stops at the first `=`.
fn base64_decode(s: &str) -> Result<Vec<u8>, DecodeError> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3 + 3);
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            _ => return Err(DecodeError::failed("invalid base64 character")),
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

/// Decrypt a manifest filename: plaintext is `filename NUL padding`; cut at the first NUL and
/// decode UTF-8 lossily. Never sanitizes: path containment is the caller's job.
pub fn decrypt_filename(b64: &str, key: &[u8; 32]) -> Result<String, DecodeError> {
    let plain = steam_decrypt(&base64_decode(b64)?, key)?;
    let end = plain.iter().position(|&b| b == 0).unwrap_or(plain.len());
    Ok(String::from_utf8_lossy(&plain[..end]).into_owned())
}

/// Output sink that refuses to grow past `cap` bytes.
struct Capped {
    buf: Vec<u8>,
    cap: usize,
    overflowed: bool,
}

impl Capped {
    fn new(cap: u64) -> Self {
        let cap = usize::try_from(cap).unwrap_or(usize::MAX);
        Self {
            buf: Vec::with_capacity(cap.min(1 << 20)),
            cap,
            overflowed: false,
        }
    }
}

impl Write for Capped {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.buf.len().saturating_add(data.len()) > self.cap {
            self.overflowed = true;
            return Err(io::Error::other("output cap exceeded"));
        }
        self.buf.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Run `reader` to the end through a sink capped at `cap`. Exceeding the cap is `size_mismatch`.
fn drain_capped<R: Read>(mut reader: R, cap: u64, what: &str) -> Result<Vec<u8>, DecodeError> {
    let mut sink = Capped::new(cap);
    match io::copy(&mut reader, &mut sink) {
        Ok(_) => Ok(sink.buf),
        Err(_) if sink.overflowed => Err(DecodeError::new(
            "size_mismatch",
            format!("{what}: output exceeds cap {cap}"),
        )),
        Err(e) => Err(DecodeError::failed(format!("{what}: {e}"))),
    }
}

fn u16_at(b: &[u8], off: usize) -> Result<u16, DecodeError> {
    b.get(off..off + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| DecodeError::failed("truncated container"))
}

fn u32_at(b: &[u8], off: usize) -> Result<u32, DecodeError> {
    b.get(off..off + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| DecodeError::failed("truncated container"))
}

/// VZ: `'VZa'(3) | ts(4) | props(5) | lzma body | crc(4) | outSize(4) | 'zv'`.
/// `expected` is the trusted size when known; `cap` bounds the output either way.
fn decode_vz(buf: &[u8], expected: Option<u64>, cap: u64) -> Result<Vec<u8>, DecodeError> {
    if buf.len() < 22 {
        return Err(DecodeError::failed(format!(
            "VZ chunk too short: {} bytes",
            buf.len()
        )));
    }
    if &buf[buf.len() - 2..] != b"zv" {
        return Err(DecodeError::new(
            "bad_footer_magic",
            "VZ chunk: bad footer magic",
        ));
    }
    let props = &buf[7..12];
    let payload = &buf[12..buf.len() - 10];
    let out_size = u32_at(buf, buf.len() - 6)?;
    if let Some(e) = expected {
        if u64::from(out_size) != e {
            return Err(DecodeError::new(
                "size_mismatch",
                format!("VZ chunk: footer size {out_size} != expected {e}"),
            ));
        }
    }
    // `header_size` is the uncompressed size written into the 13-byte LZMA-alone header.
    let run = |header_size: u64| -> Result<Vec<u8>, DecodeError> {
        let mut stream = Vec::with_capacity(13 + payload.len());
        stream.extend_from_slice(props);
        stream.extend_from_slice(&header_size.to_le_bytes());
        stream.extend_from_slice(payload);
        let dec = xz2::stream::Stream::new_lzma_decoder(u64::MAX)
            .map_err(|e| DecodeError::failed(format!("lzma init: {e}")))?;
        drain_capped(
            xz2::read::XzDecoder::new_stream(&stream[..], dec),
            cap,
            "VZ",
        )
    };
    match run(u64::from(out_size)) {
        Err(e) if e.code == "decode_failed" => {
            // Valve's client packages (webhelpers_*.zip.vz, quick 261117-ubb) end their LZMA stream
            // with an end-of-payload marker, which this liblzma rejects when the header also
            // carries a size. Depot chunks never reach here: they decode on the first attempt.
            // Retry with the size left unknown (the marker ends the stream) and require the footer
            // size, so a stream that is simply corrupt still fails.
            let out = run(u64::MAX).map_err(|_| e)?;
            if out.len() as u64 != u64::from(out_size) {
                return Err(DecodeError::new(
                    "size_mismatch",
                    format!("VZ chunk: decoded {} != footer size {out_size}", out.len()),
                ));
            }
            Ok(out)
        }
        other => other,
    }
}

/// VSZa: `'VSZa'(4) | crc(4) | zstd body | crc(4) | size(4) | pad(4) | 'zsv'`.
fn decode_vsza(buf: &[u8], expected: Option<u64>, cap: u64) -> Result<Vec<u8>, DecodeError> {
    if &buf[..4.min(buf.len())] != b"VSZa" {
        return Err(DecodeError::new(
            "bad_footer_magic",
            "zstd chunk: bad header magic",
        ));
    }
    if buf.len() < 23 || &buf[buf.len() - 3..] != b"zsv" {
        return Err(DecodeError::new(
            "bad_footer_magic",
            "zstd chunk: bad footer magic",
        ));
    }
    let declared = u64::from(u32_at(buf, buf.len() - 11)?);
    // Decompression-bomb guard: compare the untrusted footer size to the trusted one before the
    // decoder runs.
    if let Some(e) = expected {
        if declared != e {
            return Err(DecodeError::new(
                "size_mismatch",
                format!("zstd chunk: footer decompressedSize {declared} != expected {e} -- refusing to allocate"),
            ));
        }
    }
    if declared > cap {
        return Err(DecodeError::new(
            "size_mismatch",
            format!("zstd chunk: footer decompressedSize {declared} exceeds cap {cap}"),
        ));
    }
    let compressed = &buf[8..buf.len() - 15];
    let dec = zstd::stream::read::Decoder::new(compressed)
        .map_err(|e| DecodeError::failed(format!("zstd init: {e}")))?;
    drain_capped(dec, cap, "VSZa")
}

/// PK local-file-header container (method 0 stored, method 8 deflate).
fn decode_pk(buf: &[u8], expected: Option<u64>, cap: u64) -> Result<Vec<u8>, DecodeError> {
    let name_len = usize::from(u16_at(buf, 26)?);
    let extra_len = usize::from(u16_at(buf, 28)?);
    let body = buf
        .get(30 + name_len + extra_len..)
        .ok_or_else(|| DecodeError::failed("PK chunk: header exceeds buffer"))?;
    let method = u16_at(buf, 8)?;
    match method {
        0 => {
            let flags = u16_at(buf, 6)?;
            let stored_len = if flags & 0x08 != 0 {
                // Bit 3: header sizes are zero; the manifest size is the only trusted length.
                expected.ok_or_else(|| {
                    DecodeError::new(
                        "unknown_container",
                        format!(
                            "PK chunk: data descriptor without expected size; magic {}",
                            hex_preview(buf)
                        ),
                    )
                })?
            } else {
                u64::from(u32_at(buf, 18)?)
            };
            if stored_len > body.len() as u64 {
                return Err(DecodeError::new(
                    "size_mismatch",
                    format!(
                        "PK chunk: declared Stored payload length {stored_len} exceeds available bytes {}",
                        body.len()
                    ),
                ));
            }
            if stored_len > cap {
                return Err(DecodeError::new(
                    "size_mismatch",
                    format!("PK chunk: stored length {stored_len} exceeds cap {cap}"),
                ));
            }
            Ok(body[..stored_len as usize].to_vec())
        }
        8 => drain_capped(flate2::read::DeflateDecoder::new(body), cap, "PK deflate"),
        m => Err(DecodeError::new(
            "unknown_container",
            format!(
                "PK chunk: unsupported compression method {m}; magic {}",
                hex_preview(buf)
            ),
        )),
    }
}

/// Decrypt, sniff the container, decompress (output capped at `cb_original`), then check length
/// and finally SHA1 (reason codes `size_mismatch` then `sha1_mismatch`, in that order).
pub fn decode_chunk(
    raw_encrypted: &[u8],
    key: &[u8; 32],
    cb_original: u64,
    expected_sha1: &[u8; 20],
) -> Result<(Vec<u8>, ContainerKind), DecodeError> {
    let buf = steam_decrypt(raw_encrypted, key)?;
    let (data, kind) = if buf.starts_with(b"VZ") {
        (
            decode_vz(&buf, Some(cb_original), cb_original)?,
            ContainerKind::Vz,
        )
    } else if buf.starts_with(b"VS") {
        (
            decode_vsza(&buf, Some(cb_original), cb_original)?,
            ContainerKind::Vsza,
        )
    } else if buf.starts_with(b"PK") {
        (
            decode_pk(&buf, Some(cb_original), cb_original)?,
            ContainerKind::Pk,
        )
    } else {
        return Err(DecodeError::new(
            "unknown_container",
            format!("unknown chunk container; magic {}", hex_preview(&buf)),
        ));
    };

    if data.len() as u64 != cb_original {
        return Err(DecodeError::new(
            "size_mismatch",
            format!("chunk size mismatch: {} != {cb_original}", data.len()),
        ));
    }
    let got = Sha1::digest(&data);
    if got.as_slice() != expected_sha1 {
        return Err(DecodeError::new("sha1_mismatch", "chunk sha1 mismatch"));
    }
    Ok((data, kind))
}

/// Manifest wrapper, as `CdnCompression.unzip`: `VSZa`, `VZa` or a real zip (first entry, found
/// via the central directory). Decoded size is capped at [`MAX_MANIFEST_BYTES`].
pub fn unzip_manifest(buf: &[u8]) -> Result<Vec<u8>, DecodeError> {
    if buf.starts_with(b"VSZa") {
        let declared = u64::from(u32_at(buf, buf.len().saturating_sub(11))?);
        let out = decode_vsza(buf, Some(declared), MAX_MANIFEST_BYTES)?;
        check_declared(out, declared)
    } else if buf.starts_with(b"VZa") {
        let declared = u64::from(u32_at(buf, buf.len().saturating_sub(6))?);
        let out = decode_vz(buf, Some(declared), MAX_MANIFEST_BYTES)?;
        check_declared(out, declared)
    } else if buf.starts_with(b"PK\x03\x04") {
        unzip_first_entry(buf)
    } else {
        Err(DecodeError::new(
            "unknown_container",
            format!("unknown manifest compression; magic {}", hex_preview(buf)),
        ))
    }
}

fn check_declared(out: Vec<u8>, declared: u64) -> Result<Vec<u8>, DecodeError> {
    if out.len() as u64 != declared {
        return Err(DecodeError::new(
            "size_mismatch",
            format!("manifest size mismatch: {} != {declared}", out.len()),
        ));
    }
    Ok(out)
}

/// End-of-central-directory scan window: 22-byte record plus a maximal 65535-byte comment.
const EOCD_SCAN: usize = 65_557;

/// Offset of the end-of-central-directory record, scanning backwards.
fn find_eocd(buf: &[u8]) -> Result<usize, DecodeError> {
    let lo = buf.len().saturating_sub(EOCD_SCAN);
    (lo..buf.len().saturating_sub(21))
        .rev()
        .find(|&i| buf[i..i + 4] == *b"PK\x05\x06")
        .ok_or_else(|| DecodeError::failed("zip: no end of central directory"))
}

/// The body of the entry whose local header sits at `local`: stored (0) or deflated (8). The
/// caller has already applied its own size cap to `usize_`.
fn read_local_entry(
    buf: &[u8],
    local: usize,
    method: u16,
    csize: u32,
    usize_: u32,
) -> Result<Vec<u8>, DecodeError> {
    if buf.get(local..local + 4) != Some(b"PK\x03\x04") {
        return Err(DecodeError::failed("zip: bad local header"));
    }
    let name_len = usize::from(u16_at(buf, local + 26)?);
    let extra_len = usize::from(u16_at(buf, local + 28)?);
    let start = local + 30 + name_len + extra_len;
    let end = start
        .checked_add(csize as usize)
        .ok_or_else(|| DecodeError::failed("zip: entry overflows"))?;
    let body = buf
        .get(start..end)
        .ok_or_else(|| DecodeError::failed("zip: entry data outside buffer"))?;
    let out = match method {
        0 => body.to_vec(),
        8 => drain_capped(
            flate2::read::DeflateDecoder::new(body),
            u64::from(usize_),
            "zip deflate",
        )?,
        m => {
            return Err(DecodeError::new(
                "unknown_container",
                format!("zip: unsupported compression method {m}"),
            ))
        }
    };
    check_declared(out, u64::from(usize_))
}

fn unzip_first_entry(buf: &[u8]) -> Result<Vec<u8>, DecodeError> {
    let eocd = find_eocd(buf)?;
    if u16_at(buf, eocd + 10)? == 0 {
        return Err(DecodeError::failed("zip: no entries"));
    }
    let cd = usize::try_from(u32_at(buf, eocd + 16)?)
        .map_err(|_| DecodeError::failed("zip: bad central directory offset"))?;
    if buf.get(cd..cd + 4) != Some(b"PK\x01\x02") {
        return Err(DecodeError::failed("zip: bad central directory entry"));
    }
    let method = u16_at(buf, cd + 10)?;
    let csize = u32_at(buf, cd + 20)?;
    let usize_ = u32_at(buf, cd + 24)?;
    let local = usize::try_from(u32_at(buf, cd + 42)?)
        .map_err(|_| DecodeError::failed("zip: bad local header offset"))?;
    if csize == u32::MAX || usize_ == u32::MAX {
        return Err(DecodeError::failed("zip64 entries are not supported"));
    }
    if u64::from(usize_) > MAX_MANIFEST_BYTES {
        return Err(DecodeError::new(
            "size_mismatch",
            format!("zip: declared size {usize_} exceeds {MAX_MANIFEST_BYTES}"),
        ));
    }
    read_local_entry(buf, local, method, csize, usize_)
}

/// The exact bytes of the member called `name` in a zip, found by walking every central-directory
/// record (stored or deflated; no zip64). Declared size above `cap` is rejected before any
/// decoding, so a hostile archive cannot make this allocate more than `cap`. Used for the pinned
/// Steam client package, whose other entries use backslash directory names.
pub fn unzip_entry_named(buf: &[u8], name: &str, cap: u64) -> Result<Vec<u8>, DecodeError> {
    let eocd = find_eocd(buf)?;
    let count = usize::from(u16_at(buf, eocd + 10)?);
    let mut pos = usize::try_from(u32_at(buf, eocd + 16)?)
        .map_err(|_| DecodeError::failed("zip: bad central directory offset"))?;
    for _ in 0..count {
        if buf.get(pos..pos + 4) != Some(b"PK\x01\x02") {
            return Err(DecodeError::failed("zip: bad central directory entry"));
        }
        let method = u16_at(buf, pos + 10)?;
        let csize = u32_at(buf, pos + 20)?;
        let usize_ = u32_at(buf, pos + 24)?;
        let name_len = usize::from(u16_at(buf, pos + 28)?);
        let extra_len = usize::from(u16_at(buf, pos + 30)?);
        let comment_len = usize::from(u16_at(buf, pos + 32)?);
        let local = u32_at(buf, pos + 42)?;
        let name_start = pos + 46;
        let entry_name = buf
            .get(name_start..name_start + name_len)
            .ok_or_else(|| DecodeError::failed("zip: central directory name outside buffer"))?;
        if entry_name == name.as_bytes() {
            if csize == u32::MAX || usize_ == u32::MAX || local == u32::MAX {
                return Err(DecodeError::failed("zip64 entries are not supported"));
            }
            if u64::from(usize_) > cap {
                return Err(DecodeError::new(
                    "size_mismatch",
                    format!("zip: declared size {usize_} exceeds {cap}"),
                ));
            }
            let local = usize::try_from(local)
                .map_err(|_| DecodeError::failed("zip: bad local header offset"))?;
            return read_local_entry(buf, local, method, csize, usize_);
        }
        pos = name_start + name_len + extra_len + comment_len;
    }
    Err(DecodeError::failed(format!("zip: no entry named {name}")))
}

/// One central-directory record of a zip, as [`zip_listing`] reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipEntryInfo {
    /// The entry's name exactly as the archive spells it (no path is resolved or refused here).
    pub name: String,
    /// The Unix `st_mode` the archive carries (`external attributes >> 16`), `Some` only when the archive was made on
    /// Unix (the "version made by" host byte is 3). A Windows-made archive has none.
    pub unix_mode: Option<u32>,
    /// The declared uncompressed size.
    pub uncompressed_size: u64,
}

impl ZipEntryInfo {
    /// Whether the entry is a regular file by its mode: no Unix mode (a Windows-made archive, plain files) or a mode whose
    /// file type bits say regular. A symlink, directory or device is not.
    pub fn is_regular_file(&self) -> bool {
        self.unix_mode
            .is_none_or(|mode| mode & 0o170_000 == 0o100_000)
    }
}

/// Every central-directory record of a zip, in archive order: the name, the Unix mode and the declared size. Nothing is
/// extracted and no entry body is read, so a hostile archive costs only its central directory (a record count of at most
/// 65535, each bounded by the buffer). The archive's own duplicate names are listed as they stand, for the caller to
/// refuse. No zip64.
///
/// This is the in-process stand-in for `unzip -Z`: the Valve client check reads each name's mode from here, where the
/// TypeScript read it from `zipinfo`'s text.
pub fn zip_listing(buf: &[u8]) -> Result<Vec<ZipEntryInfo>, DecodeError> {
    let eocd = find_eocd(buf)?;
    let count = usize::from(u16_at(buf, eocd + 10)?);
    let mut pos = usize::try_from(u32_at(buf, eocd + 16)?)
        .map_err(|_| DecodeError::failed("zip: bad central directory offset"))?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if buf.get(pos..pos + 4) != Some(b"PK\x01\x02") {
            return Err(DecodeError::failed("zip: bad central directory entry"));
        }
        let made_by = u16_at(buf, pos + 4)?;
        let usize_ = u32_at(buf, pos + 24)?;
        let name_len = usize::from(u16_at(buf, pos + 28)?);
        let extra_len = usize::from(u16_at(buf, pos + 30)?);
        let comment_len = usize::from(u16_at(buf, pos + 32)?);
        let external = u32_at(buf, pos + 38)?;
        let name_start = pos + 46;
        let name = buf
            .get(name_start..name_start + name_len)
            .ok_or_else(|| DecodeError::failed("zip: central directory name outside buffer"))?;
        out.push(ZipEntryInfo {
            name: String::from_utf8_lossy(name).into_owned(),
            unix_mode: (made_by >> 8 == 3).then_some(external >> 16),
            uncompressed_size: u64::from(usize_),
        });
        pos = name_start + name_len + extra_len + comment_len;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_node() {
        assert_eq!(base64_decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64_decode("aGVsbG8").unwrap(), b"hello");
        assert_eq!(base64_decode("aGVs\nbG8=").unwrap(), b"hello");
        assert_eq!(base64_decode("-_-_").unwrap(), [0xfb, 0xff, 0xbf]);
        assert_eq!(base64_decode("").unwrap(), b"");
        assert!(base64_decode("a$b").is_err());
    }

    #[test]
    fn short_ciphertext_is_decode_failed() {
        let e = steam_decrypt(&[0u8; 31], &[0u8; 32]).unwrap_err();
        assert_eq!(e.code, "decode_failed");
    }

    /// A stored zip of `entries` (name, "version made by" host byte, external attributes, body): enough central directory
    /// for [`zip_listing`], with real local headers so [`unzip_entry_named`] reads it too.
    fn build_zip(entries: &[(&str, u8, u32, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, host, external, body) in entries {
            let local = out.len() as u32;
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(body);
            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&[20, *host, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&(body.len() as u32).to_le_bytes());
            central.extend_from_slice(&(body.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0]);
            central.extend_from_slice(&external.to_le_bytes());
            central.extend_from_slice(&local.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let cd_offset = out.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out
    }

    fn valve_fixture(name: &str) -> Vec<u8> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../gamelib-steambridge/tests/fixtures/valve")
            .join(name);
        std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    #[test]
    fn zip_listing_reads_the_unix_modes_and_sizes_of_the_regular_fixture() {
        let list = zip_listing(&valve_fixture("bins_win64.fixture.zip")).expect("a zip");
        let seen: Vec<(&str, Option<u32>, u64)> = list
            .iter()
            .map(|e| (e.name.as_str(), e.unix_mode, e.uncompressed_size))
            .collect();
        assert_eq!(
            seen,
            [
                ("steamclient64.dll", Some(0o100_644), 47),
                ("tier0_s64.dll", Some(0o100_644), 43),
                ("vstdlib_s64.dll", Some(0o100_644), 45),
            ]
        );
        assert!(list.iter().all(ZipEntryInfo::is_regular_file));
    }

    #[test]
    fn zip_listing_without_a_central_directory_is_an_error() {
        assert_eq!(zip_listing(&[0u8; 64]).unwrap_err().code, "decode_failed");
        assert_eq!(zip_listing(b"").unwrap_err().code, "decode_failed");
    }

    #[test]
    fn zip_listing_tells_a_symlink_a_directory_and_a_windows_entry_apart() {
        let zip = build_zip(&[
            ("link", 3, 0o120_777 << 16, b"target"),
            ("dir/", 3, 0o040_755 << 16, b""),
            ("plain", 3, 0o100_600 << 16, b"x"),
            ("dos.dll", 0, 0x20, b"y"),
        ]);
        let list = zip_listing(&zip).expect("a zip");
        let regular: Vec<(&str, bool)> = list
            .iter()
            .map(|e| (e.name.as_str(), e.is_regular_file()))
            .collect();
        assert_eq!(
            regular,
            [
                ("link", false),
                ("dir/", false),
                ("plain", true),
                ("dos.dll", true)
            ]
        );
        assert_eq!(list[3].unix_mode, None, "a Windows-made entry has no mode");
        assert_eq!(unzip_entry_named(&zip, "plain", 10).unwrap(), b"x");
    }

    #[test]
    fn zip_listing_reads_the_symlink_fixture_as_a_symlink() {
        let list = zip_listing(&valve_fixture("bins_win64.symlink.fixture.zip")).expect("a zip");
        let link = &list[0];
        assert_eq!(link.name, "steamclient64.dll");
        assert_eq!(link.unix_mode.map(|m| m & 0o170_000), Some(0o120_000));
        assert!(!link.is_regular_file());
        assert!(list[1..].iter().all(ZipEntryInfo::is_regular_file));
    }

    #[test]
    fn zip_listing_names_the_hostile_fixtures_entries_without_extracting_them() {
        let list = zip_listing(&valve_fixture("bins_win64.hostile.fixture.zip")).expect("a zip");
        let names: Vec<&str> = list.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "steamclient64.dll",
                "tier0_s64.dll",
                "vstdlib_s64.dll",
                "../escape.txt",
                "sub/steamclient64.dll"
            ]
        );
    }

    #[test]
    fn zip_listing_lists_a_duplicate_name_twice() {
        let zip = build_zip(&[
            ("a", 3, 0o100_644 << 16, b"1"),
            ("a", 3, 0o100_644 << 16, b"2"),
        ]);
        let names: Vec<String> = zip_listing(&zip)
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(names, ["a", "a"]);
    }
}
