//! The reader of nile's stored manifest (`<nile_config>/manifests/<app id>.raw`, quick 261228-8i2): which files the game
//! has, their sizes and their hashes. nile 1.2.0 can lose a file on a full disk or a dropped connection and still exit 0,
//! so GameLib looks at the files itself, against this list.
//!
//! **The format** (`nile/models/manifest.py`, the descriptor in `nile/proto/sds_proto2_pb2.py`): a 4-byte big-endian
//! length, a protobuf header of that length (field 1 is the compression, whose field 1 is 0 for none and 1 for lzma), then
//! the body. The body is a manifest whose field 1 is the repeated packages; a package's field 2 is the repeated files. nile
//! downloads the files of the first package only. The messages here name only the fields that are read.
//!
//! **The file is Amazon's, so it is not trusted.** nile checks its signature, GameLib does not. Every length is checked,
//! the file and what it unpacks to are capped, and one path that could name something outside the game's folder refuses
//! the whole manifest ([`safe_path`]). A manifest that cannot be read is `None`, never a panic.

use std::borrow::Cow;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The largest `.raw` that is read.
pub const MAX_RAW: usize = 64 * 1024 * 1024;
/// The largest body it may unpack to.
pub const MAX_BODY: u64 = 256 * 1024 * 1024;
/// The memory the lzma decoder may take. Its largest preset needs far less.
const DECODER_MEMORY: u64 = 256 * 1024 * 1024;

const NONE: i32 = 0;
const LZMA: i32 = 1;
const SHA256: i32 = 0;

/// One file of a game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestFile {
    /// Relative to the game's folder, with `/`, and safe to join to it.
    pub path: String,
    pub size: u64,
    /// The hash as the manifest holds it, whatever its algorithm: what tells two versions of a file apart.
    pub hash: Vec<u8>,
    /// The same bytes where the algorithm is sha256, the only one the contents can be checked against.
    pub sha256: Option<[u8; 32]>,
}

#[derive(Clone, PartialEq, prost::Message)]
struct Header {
    #[prost(message, optional, tag = "1")]
    compression: Option<Compression>,
}

#[derive(Clone, PartialEq, prost::Message)]
struct Compression {
    #[prost(int32, tag = "1")]
    algorithm: i32,
}

#[derive(Clone, PartialEq, prost::Message)]
struct Body {
    #[prost(message, repeated, tag = "1")]
    packages: Vec<Package>,
}

#[derive(Clone, PartialEq, prost::Message)]
struct Package {
    #[prost(message, repeated, tag = "2")]
    files: Vec<File>,
}

#[derive(Clone, PartialEq, prost::Message)]
struct File {
    #[prost(string, tag = "1")]
    path: String,
    #[prost(int64, tag = "3")]
    size: i64,
    #[prost(message, optional, tag = "5")]
    hash: Option<Hash>,
}

#[derive(Clone, PartialEq, prost::Message)]
struct Hash {
    #[prost(int32, tag = "1")]
    algorithm: i32,
    #[prost(bytes = "vec", tag = "2")]
    value: Vec<u8>,
}

/// The files of the manifest's first package; `None` for a manifest that cannot be read or cannot be trusted.
pub fn read(bytes: &[u8]) -> Option<Vec<ManifestFile>> {
    if bytes.len() > MAX_RAW {
        return None;
    }
    let (length, rest) = bytes.split_first_chunk::<4>()?;
    let length = usize::try_from(u32::from_be_bytes(*length)).ok()?;
    let header = <Header as prost::Message>::decode(rest.get(..length)?).ok()?;
    let body = &rest[length..];
    let body = match header.compression.map_or(NONE, |c| c.algorithm) {
        NONE => Cow::Borrowed(body),
        LZMA => Cow::Owned(unpack(body)?),
        _ => return None,
    };
    let body = <Body as prost::Message>::decode(body.as_ref()).ok()?;
    let package = body.packages.into_iter().next()?;
    package.files.into_iter().map(entry).collect()
}

/// An xz or a legacy lzma stream, as Python's `lzma.decompress` takes both.
fn unpack(bytes: &[u8]) -> Option<Vec<u8>> {
    let stream = xz2::stream::Stream::new_auto_decoder(DECODER_MEMORY, 0).ok()?;
    let mut out = Vec::new();
    xz2::read::XzDecoder::new_stream(bytes, stream)
        .take(MAX_BODY + 1)
        .read_to_end(&mut out)
        .ok()?;
    (out.len() as u64 <= MAX_BODY).then_some(out)
}

fn entry(file: File) -> Option<ManifestFile> {
    let (hash, sha256) = match file.hash {
        Some(hash) if hash.algorithm == SHA256 => {
            let sha256 = <[u8; 32]>::try_from(hash.value.as_slice()).ok();
            (hash.value, sha256)
        }
        Some(hash) => (hash.value, None),
        None => (Vec::new(), None),
    };
    Some(ManifestFile {
        path: safe_path(&file.path)?,
        size: u64::try_from(file.size).ok()?,
        hash,
        sha256,
    })
}

/// `path` with `/` between its components, when it can only name something below the folder it is joined to: not absolute,
/// no drive or stream (`:`), no NUL and no component of dots and spaces (Windows drops them from a name, so `.. ` is `..`).
fn safe_path(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    if path.starts_with('/') || path.contains([':', '\0']) {
        return None;
    }
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            _ if part.trim_end_matches(['.', ' ']).is_empty() => return None,
            _ => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// `path` of `folder`, joined one component at a time. For a path of [`read`], which holds no component that leaves it.
pub fn join(folder: &Path, path: &str) -> PathBuf {
    path.split('/')
        .fold(folder.to_path_buf(), |joined, part| joined.join(part))
}

/// The bytes nile would store for `files`, for the tests: the body lzma-compressed (as xz) when `compressed`.
#[cfg(feature = "testing")]
pub fn encode(files: &[ManifestFile], compressed: bool) -> Vec<u8> {
    let package = Package {
        files: files
            .iter()
            .map(|file| File {
                path: file.path.clone(),
                size: file.size as i64,
                hash: (!file.hash.is_empty()).then(|| Hash {
                    algorithm: if file.sha256.is_some() { SHA256 } else { 1 },
                    value: file.hash.clone(),
                }),
            })
            .collect(),
    };
    let body = prost::Message::encode_to_vec(&Body {
        packages: vec![package],
    });
    frame(
        if compressed { LZMA } else { NONE },
        &if compressed { pack(&body) } else { body },
    )
}

/// The length, the header and the body.
#[cfg(feature = "testing")]
fn frame(algorithm: i32, body: &[u8]) -> Vec<u8> {
    let header = prost::Message::encode_to_vec(&Header {
        compression: Some(Compression { algorithm }),
    });
    let mut out = (header.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(&header);
    out.extend_from_slice(body);
    out
}

#[cfg(feature = "testing")]
fn pack(body: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut packed = xz2::write::XzEncoder::new(Vec::new(), 0);
    packed.write_all(body).expect("memory is written");
    packed.finish().expect("memory is written")
}

#[cfg(test)]
mod tests {
    use super::*;
    use prost::Message;

    fn file(path: &str, size: i64) -> File {
        File {
            path: path.to_string(),
            size,
            hash: Some(Hash {
                algorithm: SHA256,
                value: vec![7; 32],
            }),
        }
    }

    fn body(files: Vec<File>) -> Vec<u8> {
        Body {
            packages: vec![Package { files }],
        }
        .encode_to_vec()
    }

    #[test]
    fn a_plain_and_a_packed_body_read_to_the_same_list() {
        let files = vec![
            ManifestFile {
                path: "bin\\x64\\game.exe".to_string(),
                size: 5,
                hash: vec![3; 32],
                sha256: Some([3; 32]),
            },
            ManifestFile {
                path: "./data//a.pak".to_string(),
                size: 0,
                hash: vec![4; 16],
                sha256: None,
            },
        ];
        let read_to = vec![
            ManifestFile {
                path: "bin/x64/game.exe".to_string(),
                ..files[0].clone()
            },
            ManifestFile {
                path: "data/a.pak".to_string(),
                ..files[1].clone()
            },
        ];
        assert_eq!(read(&encode(&files, false)), Some(read_to.clone()));
        assert_eq!(read(&encode(&files, true)), Some(read_to));
    }

    /// The bytes of a header without the compression field are nile's "none".
    #[test]
    fn a_header_that_names_no_compression_is_a_plain_body() {
        let mut bytes = 0u32.to_be_bytes().to_vec();
        bytes.extend(body(vec![file("a", 1)]));
        assert_eq!(read(&bytes).map(|files| files.len()), Some(1));
    }

    #[test]
    fn only_the_first_package_is_read() {
        let bytes = Body {
            packages: vec![
                Package {
                    files: vec![file("a", 1)],
                },
                Package {
                    files: vec![file("b", 1)],
                },
            ],
        }
        .encode_to_vec();
        let paths: Vec<String> = read(&frame(NONE, &bytes))
            .unwrap()
            .into_iter()
            .map(|f| f.path)
            .collect();
        assert_eq!(paths, ["a"]);
    }

    #[test]
    fn a_manifest_that_cannot_be_read_is_none() {
        let good = body(vec![file("a", 1)]);
        assert!(read(&frame(NONE, &good)).is_some(), "the control is read");
        let mut past_the_end = frame(NONE, &good);
        past_the_end[..4].copy_from_slice(&u32::MAX.to_be_bytes());
        let mut one_past = frame(NONE, b"");
        let length = one_past.len() as u32 - 3;
        one_past[..4].copy_from_slice(&length.to_be_bytes());
        let mut cut_short = frame(LZMA, &pack(&good));
        cut_short.truncate(cut_short.len() - 8);
        let cases: [(&str, Vec<u8>); 10] = [
            ("an empty file", Vec::new()),
            ("half a length", vec![0, 0]),
            ("a header length past the end", past_the_end),
            ("a header one byte past the end", one_past),
            ("an unknown compression", frame(2, &good)),
            ("a body that is no protobuf", frame(NONE, &[0xff; 16])),
            ("a body that is no lzma", frame(LZMA, &[1, 2, 3, 4])),
            ("a packed body cut short", cut_short),
            ("a negative size", frame(NONE, &body(vec![file("a", -1)]))),
            ("no package", frame(NONE, &Body::default().encode_to_vec())),
        ];
        for (what, bytes) in cases {
            assert_eq!(read(&bytes), None, "{what}");
        }
    }

    /// A readable manifest with an unknown field of `padding` zeros after it, which a decoder skips.
    fn padded(padding: usize) -> Vec<u8> {
        let mut bytes = body(vec![file("a", 1)]);
        // Field 15, length-delimited.
        bytes.push((15 << 3) | 2);
        prost::encoding::encode_varint(padding as u64, &mut bytes);
        bytes.resize(bytes.len() + padding, 0);
        bytes
    }

    #[test]
    fn a_file_over_the_cap_is_not_read() {
        let under = frame(NONE, &padded(MAX_RAW - 1024));
        assert!(under.len() <= MAX_RAW && read(&under).is_some());
        let over = frame(NONE, &padded(MAX_RAW));
        assert!(over.len() > MAX_RAW);
        assert_eq!(read(&over), None);
    }

    #[test]
    fn a_body_that_unpacks_past_the_cap_is_not_read() {
        let over = frame(LZMA, &pack(&padded(MAX_BODY as usize)));
        assert!(over.len() < MAX_RAW, "the packed bytes are small");
        assert_eq!(read(&over), None);
        let under = frame(LZMA, &pack(&padded(1024 * 1024)));
        assert!(read(&under).is_some(), "the control is read");
    }

    #[test]
    fn one_path_that_could_leave_the_folder_refuses_the_whole_manifest() {
        for path in [
            "",
            ".",
            "/etc/passwd",
            "\\Windows\\a",
            "//server/share/a",
            "\\\\server\\share\\a",
            "C:\\a",
            "c:a",
            "a/b:stream",
            "a\0b",
            "..",
            "../a",
            "a/../b",
            "a\\..\\..\\b",
            "a/.. /b",
            "a/.../b",
        ] {
            let bytes = frame(NONE, &body(vec![file("fine", 1), file(path, 1)]));
            assert_eq!(read(&bytes), None, "{path:?}");
        }
        for path in ["a..b", "..a", "a/.hidden", "a b/c.d"] {
            let bytes = frame(NONE, &body(vec![file(path, 1)]));
            assert!(read(&bytes).is_some(), "{path:?}");
        }
    }

    #[test]
    fn a_path_is_joined_below_the_folder() {
        let folder = Path::new("games").join("Title");
        assert_eq!(
            join(&folder, "a/b/c.pak"),
            folder.join("a").join("b").join("c.pak")
        );
    }
}
