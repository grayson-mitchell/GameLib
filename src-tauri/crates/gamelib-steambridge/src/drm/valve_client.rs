//! The genuine Valve client set for the DRM mode (`valveClient.ts`, Phase 56 D-04/D-05/D-06, ported in 97.1-06, D-09).
//!
//! DRM mode runs a Windows Steam game against the real `steamclient64.dll`, `tier0_s64.dll` and `vstdlib_s64.dll`. GameLib
//! ships none of them (the DRM boundary): this module fetches the current `steam_client_win64` manifest from Valve's own CDN
//! onto the user's machine, follows its `bins_win64` node to one package zip, checks the package against the manifest's own
//! `sha2` (GameLib pins no hash), and extracts exactly those three names into `valve-client/<manifestVersion>/`.
//!
//! Trust is the TypeScript's, unchanged (D-09): TLS, the three-host allowlist ([`VALVE_CLIENT_BASES`],
//! [`is_allowed_valve_url`]), no redirect followed, status exactly 200 (the [`ValveNet`] port's contract, filled by
//! [`ProdValveNet`](super::valve_net::ProdValveNet)), the manifest capped at 512 KiB and its own `sha2` checked against the
//! package. No manifest signature scheme is invented (RESEARCH Pitfall 9). The `reqwest` streamer replaces the TypeScript's
//! axios fetch.
//!
//! **The zip is read in process.** The TypeScript listed and extracted with `/usr/bin/unzip`; here the package is read into
//! memory (bounded by the manifest's size, itself at most 200 MiB), listed with `gamelib_depot::container::zip_listing`
//! (name, Unix mode, size, from the central directory), and the three DLLs are extracted by exact name with
//! `unzip_entry_named`. No `unzip` is spawned and no `zip` crate is used (Pitfall 2). A hostile entry (`../escape.txt`,
//! `sub/steamclient64.dll`) is never written: only the three fixed names are ever extracted, each into a path this module
//! builds itself.
//!
//! **Refusals** (each a `valve-verify` step error with the TypeScript's words): a package missing one of the three DLLs, one
//! listed twice, one that is a symlink or a directory (by its Unix mode; a Windows-made archive has none and counts as plain
//! files, as the TypeScript's `-rw-a--` listing did), or whose length is outside `1..=128 MiB`.
//!
//! **Single flight (STM-05).** Two concurrent [`ensure_valve_client`] calls for one app folder share one flight (one manifest
//! fetch) through [`ValveClientFlights`]. A call that is cancelled mid-download leaves nothing but a `.partial-` directory,
//! which a guard removes on drop and a later flight sweeps if the process died first, once it has sat untouched for an hour
//! (`is_abandoned`: the TypeScript launch path shares this directory and its names until 97.3, so a name alone never
//! decides, WR-01); a half-written version directory never exists, because the extracted set is verified and then renamed
//! into place.
//!
//! **Hygiene (T-28-04, T-97.1-22).** No log line and no error string carries a Valve URL, a path or response text: the
//! network answers a fixed [`NetCode`] word, and the causes below are the TypeScript's fixed phrases (with a length or a
//! DLL's own name at most).

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::future::Future;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::process::BoxFuture;
use gamelib_depot::container::{unzip_entry_named, zip_listing, ZipEntryInfo};
use gamelib_steamfiles::readers::{parse_valve_manifest, ValvePackage};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::sync::OnceCell;

use super::mode::{digits, drm_step_error, DrmStep, DrmStepError};
use super::paths::{build_drm_paths, DrmPaths};
use crate::clone::build::{random_partial_suffix, system_clock_ms};
use crate::clone::fs::{guarded_remove, hex, is_abandoned, sha256_file};

/// The three Valve CDN bases, tried in this order (`VALVE_CLIENT_BASES`).
pub const VALVE_CLIENT_BASES: [&str; 3] = [
    "https://client-update.akamai.steamstatic.com",
    "https://steamcdn-a.akamaihd.net/client",
    "https://media.steampowered.com/client",
];

/// The manifest's name under a base (`VALVE_CLIENT_MANIFEST_NAME`).
pub const VALVE_CLIENT_MANIFEST_NAME: &str = "steam_client_win64";

/// The three DLLs the client set is, and the only names ever extracted from the package (`VALVE_CLIENT_DLLS`).
pub const VALVE_CLIENT_DLLS: [&str; 3] = ["steamclient64.dll", "tier0_s64.dll", "vstdlib_s64.dll"];

/// The manifest is at most this many bytes (`MAX_VALVE_MANIFEST_BYTES`, 512 KiB).
pub const MAX_VALVE_MANIFEST_BYTES: u64 = 512 * 1024;

/// The package is at most this many bytes (`MAX_VALVE_PACKAGE_BYTES`, 200 MiB); the manifest's own size is the tighter bound.
pub const MAX_VALVE_PACKAGE_BYTES: u64 = 200 * 1024 * 1024;

/// Each extracted DLL is at most this many bytes (`MAX_VALVE_DLL_BYTES`, 128 MiB).
pub const MAX_VALVE_DLL_BYTES: u64 = 128 * 1024 * 1024;

/// One request for the manifest takes at most this long (`VALVE_MANIFEST_TIMEOUT_MS`, 30 s).
pub const VALVE_MANIFEST_TIMEOUT_MS: u64 = 30_000;

/// The package download takes at most this long (`VALVE_PACKAGE_TIMEOUT_MS`, 600 s).
pub const VALVE_PACKAGE_TIMEOUT_MS: u64 = 600_000;

/// The cached set's metadata file.
const META_NAME: &str = "valve-client.json";

/// The metadata file is at most this many bytes.
const META_MAX_BYTES: u64 = 16 * 1024;

/// The one host whose files sit at the root of its path.
const HOST_UPDATE: &str = "client-update.akamai.steamstatic.com";

fn is_url_segment(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// `isAllowedValveUrl`: `url` is exactly `https://<host>/<name>` (the update host) or `https://<host>/client/<name>` (the other
/// two), with no userinfo, port, query or fragment, a name of `[A-Za-z0-9._-]` that is not `.` and holds no `..`, and spelled
/// as the URL parser would print it (lower-case scheme and host, so a URL the parser would rewrite is refused).
pub fn is_allowed_valve_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let Some((host, path)) = rest.split_once('/') else {
        return false;
    };
    let name = if host == HOST_UPDATE {
        path
    } else if host == "steamcdn-a.akamaihd.net" || host == "media.steampowered.com" {
        match path.strip_prefix("client/") {
            Some(name) => name,
            None => return false,
        }
    } else {
        return false;
    };
    is_url_segment(name) && name != "." && !name.contains("..")
}

/// `valveManifestUrl`: the manifest's URL under `base`, `None` when it is not an allowed URL.
pub fn valve_manifest_url(base: &str) -> Option<String> {
    let url = format!("{base}/{VALVE_CLIENT_MANIFEST_NAME}");
    is_allowed_valve_url(&url).then_some(url)
}

/// `^bins_win64\.zip\.[0-9a-f]{40}$`: the package file name the manifest may name.
fn is_package_file(file: &str) -> bool {
    file.strip_prefix("bins_win64.zip.")
        .is_some_and(|hash| is_lower_hex(hash, 40))
}

fn is_lower_hex(text: &str, len: usize) -> bool {
    text.len() == len && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// `valvePackageUrl`: the package's URL under `base`, `None` for a file name that is not `bins_win64.zip.<40 hex>` or a URL
/// that is not allowed.
pub fn valve_package_url(base: &str, file: &str) -> Option<String> {
    if !is_package_file(file) {
        return None;
    }
    let url = format!("{base}/{file}");
    is_allowed_valve_url(&url).then_some(url)
}

// ---------------------------------------------------------------------------------------------
// The network port
// ---------------------------------------------------------------------------------------------

/// Why one network call failed: a fixed word, never a URL, a path or response text (`request_code` style).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetCode {
    /// The request or the whole download ran past its bound.
    Timeout,
    /// The connection could not be made.
    Connect,
    /// Any other transport failure.
    Request,
    /// The status was not exactly 200 (a redirect included: none is followed).
    Status,
    /// The body was larger than the cap asked for.
    Oversize,
    /// The destination file could not be written.
    Io,
    /// GameLib is quitting, or the caller cancelled: the other bases are not tried.
    Cancelled,
}

impl NetCode {
    /// The word, the cause text of a failed base and the code a recording names.
    pub const fn as_str(self) -> &'static str {
        match self {
            NetCode::Timeout => "timeout",
            NetCode::Connect => "connect",
            NetCode::Request => "request",
            NetCode::Status => "status",
            NetCode::Oversize => "oversize",
            NetCode::Io => "io",
            NetCode::Cancelled => "cancelled",
        }
    }

    /// The code a word names, `None` for a word that is not one.
    pub fn from_word(word: &str) -> Option<NetCode> {
        [
            NetCode::Timeout,
            NetCode::Connect,
            NetCode::Request,
            NetCode::Status,
            NetCode::Oversize,
            NetCode::Io,
            NetCode::Cancelled,
        ]
        .into_iter()
        .find(|code| code.as_str() == word)
    }
}

/// What a finished download measured: the bytes written and their sha256 (lowercase hex).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Downloaded {
    pub bytes: u64,
    pub sha256: String,
}

/// The Valve client's one network port (`ValveFetchText` and `ValveFetchToFile`). The caller (this module) has already
/// checked the URL against [`is_allowed_valve_url`]; the port's contract is the rest of the trust model: HTTPS, no redirect
/// followed, a status of exactly 200, `max_bytes` enforced as the body arrives (a body over it is [`NetCode::Oversize`] and
/// leaves nothing), and the per-request time bound.
pub trait ValveNet: Send + Sync {
    /// GETs `url` and returns its body, at most `max_bytes` of it.
    fn get(&self, url: &str, max_bytes: u64) -> BoxFuture<Result<Vec<u8>, NetCode>>;

    /// GETs `url` into the new file `dest` (which must not exist), at most `max_bytes` of it. On any failure `dest` is gone.
    fn download(
        &self,
        url: &str,
        dest: &Path,
        max_bytes: u64,
    ) -> BoxFuture<Result<Downloaded, NetCode>>;
}

// ---------------------------------------------------------------------------------------------
// The answer
// ---------------------------------------------------------------------------------------------

/// Where the verified set came from (`source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValveSource {
    /// A verified per-version directory was already there: no network call was made.
    Cache,
    /// The set was fetched, verified and put in place by this call.
    Download,
}

impl ValveSource {
    /// `cache` or `download`, the TypeScript's words.
    pub const fn as_str(self) -> &'static str {
        match self {
            ValveSource::Cache => "cache",
            ValveSource::Download => "download",
        }
    }
}

/// The three DLLs' paths inside the version directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValveDlls {
    pub steamclient64: PathBuf,
    pub tier0: PathBuf,
    pub vstdlib: PathBuf,
}

/// The verified client set (`ValveClientReady`): every file in it hashed against `valve-client.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValveClientReady {
    /// `<appFolder>/steam-bridge/drm/valve-client/<manifestVersion>`.
    pub client_dir: PathBuf,
    pub manifest_version: String,
    pub dlls: ValveDlls,
    pub source: ValveSource,
}

fn ready_for(dir: &Path, manifest_version: &str, source: ValveSource) -> ValveClientReady {
    ValveClientReady {
        client_dir: dir.to_path_buf(),
        manifest_version: manifest_version.to_string(),
        dlls: ValveDlls {
            steamclient64: dir.join("steamclient64.dll"),
            tier0: dir.join("tier0_s64.dll"),
            vstdlib: dir.join("vstdlib_s64.dll"),
        },
        source,
    }
}

type Answer = Result<ValveClientReady, DrmStepError>;
type Cell = Arc<OnceCell<Answer>>;

/// The per-app-folder single-flight table (the TypeScript's per-instance `inFlight` map). Two [`ensure_valve_client`] calls
/// for one Valve client root share one flight; a settled flight is forgotten, so a later call runs its own.
#[derive(Default)]
pub struct ValveClientFlights {
    in_flight: Mutex<HashMap<String, Cell>>,
}

/// Removes the leader's entry when the leader's future ends, however it ends.
struct Leader<'a> {
    flights: &'a ValveClientFlights,
    key: &'a str,
    cell: Cell,
}

impl Drop for Leader<'_> {
    fn drop(&mut self) {
        let mut map = self
            .flights
            .in_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if map
            .get(self.key)
            .is_some_and(|held| Arc::ptr_eq(held, &self.cell))
        {
            map.remove(self.key);
        }
    }
}

impl ValveClientFlights {
    /// An empty table.
    pub fn new() -> ValveClientFlights {
        ValveClientFlights::default()
    }

    /// The Valve client roots a flight is running for right now.
    pub fn in_flight_keys(&self) -> Vec<String> {
        self.in_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect()
    }

    async fn share<F, Fut>(&self, key: &str, run: F) -> Answer
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Answer>,
    {
        let (cell, leads) = {
            let mut map = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
            match map.get(key) {
                Some(cell) => (Arc::clone(cell), false),
                None => {
                    let cell: Cell = Arc::new(OnceCell::new());
                    map.insert(key.to_string(), Arc::clone(&cell));
                    (cell, true)
                }
            }
        };
        let _leader = leads.then(|| Leader {
            flights: self,
            key,
            cell: Arc::clone(&cell),
        });
        cell.get_or_init(run).await.clone()
    }
}

// ---------------------------------------------------------------------------------------------
// The cache's verify
// ---------------------------------------------------------------------------------------------

/// `valveClientDir`'s version names: `^[0-9]{1,20}$`.
fn is_version(name: &str) -> bool {
    digits(name, 20)
}

/// The version directories under `root`, newest first (a longer name, then a larger one, comes first).
fn list_version_dirs(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| is_version(n))
                .collect()
        })
        .unwrap_or_default();
    names.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| b.cmp(a)));
    names
}

/// The directory a verified set must hold, sorted: the three DLLs and the metadata file.
fn expected_entries() -> Vec<String> {
    let mut names: Vec<String> = VALVE_CLIENT_DLLS.iter().map(|n| (*n).to_string()).collect();
    names.push(META_NAME.to_string());
    names.sort();
    names
}

/// `verifyValveClientDir`: `dir` is a real directory holding exactly the three DLLs and `valve-client.json`, the metadata is
/// well formed, and every DLL is a regular file whose size and sha256 are the metadata's. The manifest version the metadata
/// names, or the reason it is not a verified set (a fixed phrase: never a path).
fn verify_valve_client_dir(dir: &Path) -> Result<String, String> {
    let meta = fs::symlink_metadata(dir).map_err(|_| "unreadable".to_string())?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err("not a real directory".to_string());
    }
    let mut entries: Vec<String> = fs::read_dir(dir)
        .map_err(|_| "unreadable".to_string())?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    entries.sort();
    if entries != expected_entries() {
        return Err("unexpected directory contents".to_string());
    }
    let meta_path = dir.join(META_NAME);
    let mst = fs::symlink_metadata(&meta_path).map_err(|_| "unreadable".to_string())?;
    if !mst.is_file() || mst.file_type().is_symlink() || mst.len() > META_MAX_BYTES {
        return Err("bad metadata file".to_string());
    }
    let text = fs::read_to_string(&meta_path).map_err(|_| "unreadable".to_string())?;
    let meta: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| "bad metadata file".to_string())?;
    let manifest_version = meta["manifestVersion"].as_str().filter(|v| is_version(v));
    let package_file = meta["packageFile"].as_str().filter(|f| is_package_file(f));
    let package_sha2 = meta["packageSha2"].as_str().filter(|s| is_lower_hex(s, 64));
    let (true, Some(manifest_version), Some(_), Some(_)) = (
        meta["schema"] == serde_json::json!(1),
        manifest_version,
        package_file,
        package_sha2,
    ) else {
        return Err("bad metadata fields".to_string());
    };
    for name in VALVE_CLIENT_DLLS {
        let entry = &meta["files"][name];
        let (Some(size), Some(sha256)) = (
            entry["size"].as_u64(),
            entry["sha256"].as_str().filter(|s| is_lower_hex(s, 64)),
        ) else {
            return Err(format!("bad metadata for {name}"));
        };
        let full = dir.join(name);
        let fst = fs::symlink_metadata(&full).map_err(|_| "unreadable".to_string())?;
        if !fst.is_file() || fst.file_type().is_symlink() {
            return Err(format!("{name} is not a regular file"));
        }
        if fst.len() != size {
            return Err(format!("{name} has the wrong size"));
        }
        if sha256_file(&full).map_err(|_| "unreadable".to_string())? != sha256 {
            return Err(format!("{name} sha256 mismatch"));
        }
    }
    Ok(manifest_version.to_string())
}

// ---------------------------------------------------------------------------------------------
// The package's checks
// ---------------------------------------------------------------------------------------------

/// `parseListing`: the package lists each of the three DLLs exactly once, as a regular file of `1..=128 MiB`. The first
/// duplicate (in archive order) is refused before a missing or irregular entry (in [`VALVE_CLIENT_DLLS`] order), as the
/// TypeScript read `unzip -Z`. Entries with any other name (`../escape.txt`, `sub/steamclient64.dll`) are not looked at: they
/// are never extracted, so they cannot do anything.
fn check_listing(entries: &[ZipEntryInfo]) -> Result<(), String> {
    let mut seen: HashMap<&str, &ZipEntryInfo> = HashMap::new();
    for entry in entries {
        if VALVE_CLIENT_DLLS.contains(&entry.name.as_str())
            && seen.insert(entry.name.as_str(), entry).is_some()
        {
            return Err(format!("duplicate entry {}", entry.name));
        }
    }
    for name in VALVE_CLIENT_DLLS {
        let Some(entry) = seen.get(name) else {
            return Err(format!("package lacks {name}"));
        };
        if !entry.is_regular_file() {
            return Err(format!("{name} is not a regular file"));
        }
        let len = entry.uncompressed_size;
        if !(1..=MAX_VALVE_DLL_BYTES).contains(&len) {
            return Err(format!("{name} length {len} out of range"));
        }
    }
    Ok(())
}

/// What `valve-client.json` holds for one DLL.
#[derive(Serialize)]
struct FileMeta {
    size: u64,
    sha256: String,
}

/// `valve-client.json`, in the TypeScript's member order and compact spelling (`JSON.stringify`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ValveMeta {
    schema: u8,
    manifest_version: String,
    package_file: String,
    package_sha2: String,
    files: BTreeMap<String, FileMeta>,
}

// ---------------------------------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------------------------------

/// A directory of the owner's alone (`0700` on unix).
fn make_private_dir(path: &Path, recursive: bool) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(recursive);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

/// Writes `bytes` to the new file `path` (it must not exist) with `mode` on unix.
fn write_new(path: &Path, bytes: &[u8], mode: u32) -> std::io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(mode);
    }
    #[cfg(not(unix))]
    let _ = mode;
    let mut file = options.open(path)?;
    file.write_all(bytes)
}

/// The lowercase hex sha256 of `bytes`.
fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// The `.partial-` directory of one flight, removed when it ends however it ends (a download that was cancelled leaves
/// nothing behind, and the partial is never a version directory).
struct Partial {
    root: PathBuf,
    dir: PathBuf,
}

impl Partial {
    /// Makes `<root>/.partial-<six random characters>` (`mkdtemp`), `0700`.
    fn create(root: &Path) -> std::io::Result<Partial> {
        let mut last = None;
        for _ in 0..8 {
            let dir = root.join(format!(".partial-{}", random_partial_suffix()));
            match make_private_dir(&dir, false) {
                Ok(()) => {
                    return Ok(Partial {
                        root: root.to_path_buf(),
                        dir,
                    })
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = Some(e),
                Err(e) => return Err(e),
            }
        }
        Err(last.unwrap_or_else(|| std::io::ErrorKind::AlreadyExists.into()))
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        let _ = guarded_remove(&self.root.to_string_lossy(), &self.dir.to_string_lossy());
    }
}

/// Removes the `.partial-` and `.stale-` directories an earlier process left under `root` (it was killed mid-flight), but
/// only those [`is_abandoned`] says nothing has touched for an hour (WR-01, T-97.1-48). Run at the head of a flight, before
/// the cache check, so it runs on a pure cache hit too.
///
/// This flight is the only one for its root *inside Rust*. Until 97.3 the TypeScript launch path (`valveClient.ts`) writes
/// the same directory with the same names (D-13) and the flight table cannot see it, so a name alone never decides: a
/// fresh partial may be another process's download in progress.
fn sweep_leftovers(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if (name.starts_with(".partial-") || name.starts_with(".stale-"))
            && is_abandoned(&entry.path())
        {
            let _ = guarded_remove(&root.to_string_lossy(), &entry.path().to_string_lossy());
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The step
// ---------------------------------------------------------------------------------------------

fn fail(step: DrmStep, cause: &str) -> DrmStepError {
    drm_step_error(step, cause)
}

/// What the install after the download needs, owned so it can run on a blocking thread.
struct Install {
    paths: DrmPaths,
    partial: PathBuf,
    zip: PathBuf,
    pkg: ValvePackage,
    target: PathBuf,
}

/// The package on disk to the verified version directory: size, sha256 against the manifest, the in-process listing, the
/// three extractions, `valve-client.json`, the verify of the extracted set, the rename into place and the prune of older
/// versions.
fn install_package(job: &Install) -> Answer {
    let verify = |cause: &str| fail(DrmStep::ValveVerify, cause);
    let zst = fs::symlink_metadata(&job.zip).map_err(|_| verify("unzip listing failed"))?;
    if !zst.is_file() || zst.file_type().is_symlink() || zst.len() != job.pkg.size {
        return Err(verify(&format!(
            "package size {} does not match manifest {}",
            zst.len(),
            job.pkg.size
        )));
    }
    let buf = fs::read(&job.zip).map_err(|_| verify("unzip listing failed"))?;
    if sha256_hex(&buf) != job.pkg.sha2 {
        return Err(verify("package sha256 does not match manifest sha2"));
    }
    let listing = zip_listing(&buf).map_err(|_| verify("unzip listing failed"))?;
    check_listing(&listing).map_err(|why| verify(&why))?;

    let out_dir = job.partial.join("out");
    make_private_dir(&out_dir, false).map_err(|_| verify("unzip extraction failed"))?;
    let mut files = BTreeMap::new();
    for name in VALVE_CLIENT_DLLS {
        // Exact names only, never a bare extract-all: a traversal or nested entry has no way in.
        let bytes = unzip_entry_named(&buf, name, MAX_VALVE_DLL_BYTES)
            .map_err(|_| verify("unzip extraction failed"))?;
        write_new(&out_dir.join(name), &bytes, 0o644)
            .map_err(|_| verify("unzip extraction failed"))?;
        if !(1..=MAX_VALVE_DLL_BYTES).contains(&(bytes.len() as u64)) {
            return Err(verify(&format!("{name} size out of range")));
        }
        files.insert(
            name.to_string(),
            FileMeta {
                size: bytes.len() as u64,
                sha256: sha256_hex(&bytes),
            },
        );
    }
    let meta = ValveMeta {
        schema: 1,
        manifest_version: job.pkg.manifest_version.clone(),
        package_file: job.pkg.file.clone(),
        package_sha2: job.pkg.sha2.clone(),
        files,
    };
    let meta_text =
        serde_json::to_string(&meta).map_err(|_| verify("extracted files: bad metadata file"))?;
    write_new(&out_dir.join(META_NAME), meta_text.as_bytes(), 0o600)
        .map_err(|_| verify("extracted files: bad metadata file"))?;
    verify_valve_client_dir(&out_dir).map_err(|why| verify(&format!("extracted files: {why}")))?;

    let root = &job.paths.valve_client_root;
    let stale = root.join(format!(
        ".stale-{}-{}",
        std::process::id(),
        system_clock_ms()
    ));
    let moved_aside =
        fs::symlink_metadata(&job.target).is_ok() && fs::rename(&job.target, &stale).is_ok();
    let renamed = fs::rename(&out_dir, &job.target);
    if moved_aside {
        let _ = guarded_remove(&root.to_string_lossy(), &stale.to_string_lossy());
    }
    if let Err(e) = renamed {
        // Another process put the same version there first: its set is as good if it verifies.
        if verify_valve_client_dir(&job.target).is_ok() {
            return Ok(ready_for(
                &job.target,
                &job.pkg.manifest_version,
                ValveSource::Download,
            ));
        }
        return Err(verify(&format!("install failed: {:?}", e.kind())));
    }

    // Best-effort prune of older versions: the DLLs are copied into the bottle, so no running process uses the cache dir.
    for version in list_version_dirs(root) {
        if version == job.pkg.manifest_version {
            continue;
        }
        let Some(old) = job.paths.valve_client_dir(&version) else {
            continue;
        };
        if fs::symlink_metadata(&old).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink()) {
            let _ = guarded_remove(&root.to_string_lossy(), &old.to_string_lossy());
        }
    }
    log::info!(
        "valve client: downloaded and verified {}",
        job.pkg.manifest_version
    );
    Ok(ready_for(
        &job.target,
        &job.pkg.manifest_version,
        ValveSource::Download,
    ))
}

/// One flight: the cache first, then the manifest, the package and the install.
async fn install_once(net: &dyn ValveNet, paths: DrmPaths) -> Answer {
    let root = paths.valve_client_root.clone();
    make_private_dir(&root, true).map_err(|_| {
        fail(
            DrmStep::ValveVerify,
            "valve-client root is not a real directory",
        )
    })?;
    let rst = fs::symlink_metadata(&root).map_err(|_| {
        fail(
            DrmStep::ValveVerify,
            "valve-client root is not a real directory",
        )
    })?;
    if !rst.is_dir() || rst.file_type().is_symlink() {
        return Err(fail(
            DrmStep::ValveVerify,
            "valve-client root is not a real directory",
        ));
    }
    sweep_leftovers(&root);

    // Cache first (D-05): a verified per-version dir needs no network.
    for version in list_version_dirs(&root) {
        let Some(dir) = paths.valve_client_dir(&version) else {
            continue;
        };
        if let Ok(manifest_version) = verify_valve_client_dir(&dir) {
            log::info!("valve client: using cached {version}");
            return Ok(ready_for(&dir, &manifest_version, ValveSource::Cache));
        }
    }

    let mut manifest: Option<(Vec<u8>, &str)> = None;
    let mut last = "no base tried";
    for base in VALVE_CLIENT_BASES {
        let Some(url) = valve_manifest_url(base) else {
            continue;
        };
        match net.get(&url, MAX_VALVE_MANIFEST_BYTES).await {
            Ok(bytes) => {
                manifest = Some((bytes, base));
                break;
            }
            Err(code) => {
                last = code.as_str();
                if code == NetCode::Cancelled {
                    break;
                }
            }
        }
    }
    let Some((manifest_bytes, winning)) = manifest else {
        return Err(fail(
            DrmStep::ValveFetch,
            &format!("all Valve CDN bases failed: {last}"),
        ));
    };

    // Write-then-path (75 D-05): the run's own 0700 partial dir, removed when this flight ends.
    let partial = Partial::create(&root).map_err(|_| {
        fail(
            DrmStep::ValveVerify,
            "unable to create the partial directory",
        )
    })?;
    let manifest_path = partial.dir.join("manifest.vdf");
    write_new(&manifest_path, &manifest_bytes, 0o600)
        .map_err(|_| fail(DrmStep::ValveVerify, "manifest: not text"))?;
    let parsed = parse_valve_manifest(&manifest_path);
    let Some(pkg) = parsed.pkg.filter(|_| parsed.ok) else {
        let reason = parsed
            .reason
            .unwrap_or_else(|| "manifest did not parse".to_string());
        return Err(fail(DrmStep::ValveVerify, &format!("manifest: {reason}")));
    };
    let Some(target) = paths.valve_client_dir(&pkg.manifest_version) else {
        return Err(fail(DrmStep::ValveVerify, "manifest: bad version"));
    };

    let zip = partial.dir.join("package.zip");
    let bases =
        std::iter::once(winning).chain(VALVE_CLIENT_BASES.into_iter().filter(|b| *b != winning));
    let mut fetched = false;
    last = "no base tried";
    let cap = pkg.size.min(MAX_VALVE_PACKAGE_BYTES);
    for base in bases {
        let Some(url) = valve_package_url(base, &pkg.file) else {
            continue;
        };
        let _ = fs::remove_file(&zip);
        match net.download(&url, &zip, cap).await {
            Ok(_) => {
                fetched = true;
                break;
            }
            Err(code) => {
                last = code.as_str();
                if code == NetCode::Cancelled {
                    break;
                }
            }
        }
    }
    if !fetched {
        return Err(fail(
            DrmStep::ValveFetch,
            &format!("all Valve CDN bases failed: {last}"),
        ));
    }

    let job = Install {
        paths,
        partial: partial.dir.clone(),
        zip,
        pkg,
        target,
    };
    // Reading, hashing and extracting a package of up to 200 MiB is blocking work: off the async worker.
    tokio::task::spawn_blocking(move || install_package(&job))
        .await
        .unwrap_or_else(|_| Err(fail(DrmStep::ValveVerify, "install task failed")))
}

/// `ensureValveClient`: the verified Valve client DLLs for `app_folder`, from the per-manifest-version cache when one verifies
/// (no network call), otherwise after one bounded download. Two concurrent calls for one app folder share one flight. Every
/// failure is a step error, `valve-fetch` for the transport and `valve-verify` for the content, with a fixed cause.
pub async fn ensure_valve_client(
    net: &dyn ValveNet,
    flights: &ValveClientFlights,
    app_folder: &Path,
) -> Result<ValveClientReady, DrmStepError> {
    let Some(paths) = build_drm_paths(app_folder) else {
        return Err(fail(DrmStep::ValveFetch, "invalid app folder"));
    };
    let key = paths.valve_client_root.to_string_lossy().into_owned();
    let answer = flights.share(&key, || install_once(net, paths)).await;
    if let Err(e) = &answer {
        log::warn!("valve client: {} {}", e.step.as_str(), e.cause);
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEX40: &str = "1f91da2609327de9658146b01307e89a13cc1ef8";

    #[test]
    fn the_three_bases_and_the_unit_test_urls_are_allowed() {
        for url in [
            "https://client-update.akamai.steamstatic.com/steam_client_win64".to_string(),
            "https://steamcdn-a.akamaihd.net/client/steam_client_win64".to_string(),
            format!("https://media.steampowered.com/client/bins_win64.zip.{HEX40}"),
        ] {
            assert!(is_allowed_valve_url(&url), "{url}");
        }
    }

    #[test]
    fn every_url_the_typescript_refused_is_refused() {
        for url in [
            "http://client-update.akamai.steamstatic.com/steam_client_win64",
            "https://steamcdn-a.akamaihd.net/other/x",
            "https://evil.example/steam_client_win64",
            "https://client-update.akamai.steamstatic.com.evil.example/x",
            "https://user@client-update.akamai.steamstatic.com/x",
            "https://client-update.akamai.steamstatic.com:8443/x",
            "https://client-update.akamai.steamstatic.com/x?y=1",
            "https://client-update.akamai.steamstatic.com/x#frag",
            "https://steamcdn-a.akamaihd.net/client/../x",
            "https://steamcdn-a.akamaihd.net/client/%2e%2e",
            "https://steamcdn-a.akamaihd.net/client/a/b",
            "https://client-update.akamai.steamstatic.com/a/b",
            "https://CLIENT-UPDATE.akamai.steamstatic.com/x",
            "https://client-update.akamai.steamstatic.com",
            "https://client-update.akamai.steamstatic.com/",
            "https://client-update.akamai.steamstatic.com/..",
            "https://client-update.akamai.steamstatic.com/a..b",
            "not a url",
            "",
        ] {
            assert!(!is_allowed_valve_url(url), "{url}");
        }
    }

    #[test]
    fn the_builders_name_each_base_and_refuse_a_bad_file() {
        for base in VALVE_CLIENT_BASES {
            assert_eq!(
                valve_manifest_url(base).as_deref(),
                Some(format!("{base}/steam_client_win64").as_str())
            );
            let file = format!("bins_win64.zip.{HEX40}");
            assert_eq!(
                valve_package_url(base, &file).as_deref(),
                Some(format!("{base}/{file}").as_str())
            );
        }
        assert_eq!(valve_package_url(VALVE_CLIENT_BASES[0], "../x"), None);
        assert_eq!(
            valve_package_url(VALVE_CLIENT_BASES[0], "bins_win64.zip.ZZ"),
            None
        );
        assert_eq!(valve_manifest_url("https://evil.example"), None);
    }

    #[test]
    fn the_three_dll_names_are_the_ones_the_typescript_named() {
        assert_eq!(
            VALVE_CLIENT_DLLS,
            ["steamclient64.dll", "tier0_s64.dll", "vstdlib_s64.dll"]
        );
    }

    #[test]
    fn net_codes_round_trip_through_their_words() {
        for word in [
            "timeout",
            "connect",
            "request",
            "status",
            "oversize",
            "io",
            "cancelled",
        ] {
            assert_eq!(NetCode::from_word(word).map(NetCode::as_str), Some(word));
        }
        assert_eq!(NetCode::from_word("unscripted"), None);
    }

    fn entry(name: &str, mode: Option<u32>, size: u64) -> ZipEntryInfo {
        ZipEntryInfo {
            name: name.to_string(),
            unix_mode: mode,
            uncompressed_size: size,
        }
    }

    fn good() -> Vec<ZipEntryInfo> {
        VALVE_CLIENT_DLLS
            .iter()
            .map(|n| entry(n, Some(0o100_644), 40))
            .collect()
    }

    #[test]
    fn a_regular_listing_is_accepted_and_extra_names_are_not_looked_at() {
        assert_eq!(check_listing(&good()), Ok(()));
        let mut hostile = good();
        hostile.push(entry("../escape.txt", Some(0o100_644), 8));
        hostile.push(entry("sub/steamclient64.dll", Some(0o120_777), 13));
        assert_eq!(check_listing(&hostile), Ok(()));
    }

    #[test]
    fn a_windows_made_listing_with_plain_files_is_accepted() {
        let windows: Vec<ZipEntryInfo> = VALVE_CLIENT_DLLS
            .iter()
            .map(|n| entry(n, None, 40))
            .collect();
        assert_eq!(check_listing(&windows), Ok(()));
    }

    #[test]
    fn a_duplicate_name_is_refused() {
        let mut dup = good();
        dup.push(entry("tier0_s64.dll", Some(0o100_644), 40));
        assert_eq!(
            check_listing(&dup),
            Err("duplicate entry tier0_s64.dll".to_string())
        );
    }

    #[test]
    fn a_symlink_a_directory_a_missing_and_a_sized_wrong_entry_are_refused() {
        let mut link = good();
        link[0] = entry("steamclient64.dll", Some(0o120_777), 10);
        assert_eq!(
            check_listing(&link),
            Err("steamclient64.dll is not a regular file".to_string())
        );
        let mut dir = good();
        dir[1] = entry("tier0_s64.dll", Some(0o040_755), 0);
        assert_eq!(
            check_listing(&dir),
            Err("tier0_s64.dll is not a regular file".to_string())
        );
        assert_eq!(
            check_listing(&good()[..2]),
            Err("package lacks vstdlib_s64.dll".to_string())
        );
        let mut empty = good();
        empty[2] = entry("vstdlib_s64.dll", Some(0o100_644), 0);
        assert_eq!(
            check_listing(&empty),
            Err("vstdlib_s64.dll length 0 out of range".to_string())
        );
        let mut huge = good();
        huge[0] = entry(
            "steamclient64.dll",
            Some(0o100_644),
            MAX_VALVE_DLL_BYTES + 1,
        );
        assert!(check_listing(&huge).is_err());
    }

    #[test]
    fn the_meta_file_is_the_typescripts_compact_spelling() {
        let mut files = BTreeMap::new();
        files.insert(
            "steamclient64.dll".to_string(),
            FileMeta {
                size: 47,
                sha256: "a".repeat(64),
            },
        );
        let meta = ValveMeta {
            schema: 1,
            manifest_version: "1792618285".to_string(),
            package_file: format!("bins_win64.zip.{HEX40}"),
            package_sha2: "b".repeat(64),
            files,
        };
        let text = serde_json::to_string(&meta).expect("serialises");
        assert!(text.starts_with(
            r#"{"schema":1,"manifestVersion":"1792618285","packageFile":"bins_win64.zip."#
        ));
        assert!(text.contains(r#""files":{"steamclient64.dll":{"size":47,"sha256":""#));
    }

    #[test]
    fn version_directories_are_listed_newest_first() {
        let dir = tempfile::tempdir().expect("a temp dir");
        for name in ["999", "1000", "1001", ".partial-abc", "x1", "20"] {
            fs::create_dir(dir.path().join(name)).expect("make a dir");
        }
        assert_eq!(list_version_dirs(dir.path()), ["1001", "1000", "999", "20"]);
    }

    // The flights below run the real client over a counting network and the committed fixture zip, in a temp app folder.
    #[cfg(unix)]
    mod flights {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::Duration;

        use super::*;
        use crate::clone::fs::backdate;

        fn fixture(name: &str) -> Vec<u8> {
            fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/valve")
                    .join(name),
            )
            .unwrap_or_else(|e| panic!("{name}: {e}"))
        }

        /// A manifest whose `bins_win64` node describes `zip`.
        fn manifest_for(zip: &[u8]) -> Vec<u8> {
            format!(
                "\"win64\"\n{{\n\t\"version\"\t\t\"1792618285\"\n\t\"bins_win64\"\n\t{{\n\t\t\"file\"\t\t\"bins_win64.zip.{}\"\n\t\t\"size\"\t\t\"{}\"\n\t\t\"sha2\"\t\t\"{}\"\n\t}}\n}}\n",
                "ab".repeat(20),
                zip.len(),
                sha256_hex(zip)
            )
            .into_bytes()
        }

        /// What a download does on the fake network.
        #[derive(Clone, Copy)]
        enum OnDownload {
            Serve,
            Hang,
        }

        struct CountingNet {
            zip: Vec<u8>,
            gets: AtomicUsize,
            downloads: AtomicUsize,
            on_download: OnDownload,
        }

        impl CountingNet {
            fn new(on_download: OnDownload) -> CountingNet {
                CountingNet {
                    zip: fixture("bins_win64.fixture.zip"),
                    gets: AtomicUsize::new(0),
                    downloads: AtomicUsize::new(0),
                    on_download,
                }
            }
        }

        impl ValveNet for CountingNet {
            fn get(&self, _url: &str, _max_bytes: u64) -> BoxFuture<Result<Vec<u8>, NetCode>> {
                self.gets.fetch_add(1, Ordering::SeqCst);
                let body = manifest_for(&self.zip);
                Box::pin(async move {
                    // Long enough for a second caller to arrive and join this flight.
                    tokio::time::sleep(Duration::from_millis(30)).await;
                    Ok(body)
                })
            }

            fn download(
                &self,
                _url: &str,
                dest: &Path,
                _max_bytes: u64,
            ) -> BoxFuture<Result<Downloaded, NetCode>> {
                self.downloads.fetch_add(1, Ordering::SeqCst);
                let dest = dest.to_path_buf();
                let zip = self.zip.clone();
                let on = self.on_download;
                Box::pin(async move {
                    write_new(&dest, &zip, 0o600).map_err(|_| NetCode::Io)?;
                    if matches!(on, OnDownload::Hang) {
                        std::future::pending::<()>().await;
                    }
                    Ok(Downloaded {
                        bytes: zip.len() as u64,
                        sha256: sha256_hex(&zip),
                    })
                })
            }
        }

        fn app_folder() -> tempfile::TempDir {
            tempfile::Builder::new()
                .prefix("gamelib-valve-")
                .tempdir()
                .expect("an app folder")
        }

        fn names_under(root: &Path) -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(root)
                .map(|entries| {
                    entries
                        .filter_map(Result::ok)
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default();
            names.sort();
            names
        }

        #[tokio::test]
        async fn two_concurrent_calls_share_one_flight_and_one_manifest_fetch() {
            let app = app_folder();
            let net = CountingNet::new(OnDownload::Serve);
            let flights = ValveClientFlights::new();
            let (a, b) = tokio::join!(
                ensure_valve_client(&net, &flights, app.path()),
                ensure_valve_client(&net, &flights, app.path()),
            );
            let a = a.expect("the first call is served");
            assert_eq!(Ok(a.clone()), b, "both calls answer the same ready value");
            assert_eq!(a.source, ValveSource::Download);
            assert_eq!(net.gets.load(Ordering::SeqCst), 1, "one manifest fetch");
            assert_eq!(net.downloads.load(Ordering::SeqCst), 1, "one package fetch");
            assert!(
                flights.in_flight_keys().is_empty(),
                "the flight is forgotten"
            );
            // The next call finds the verified set: no network at all.
            let again = ensure_valve_client(&net, &flights, app.path())
                .await
                .expect("served from the cache");
            assert_eq!(again.source, ValveSource::Cache);
            assert_eq!(net.gets.load(Ordering::SeqCst), 1);
        }

        #[tokio::test]
        async fn a_cancelled_download_leaves_no_partial_and_no_version_directory() {
            let app = app_folder();
            let net = CountingNet::new(OnDownload::Hang);
            let flights = ValveClientFlights::new();
            let cancelled = tokio::time::timeout(
                Duration::from_millis(300),
                ensure_valve_client(&net, &flights, app.path()),
            )
            .await;
            assert!(cancelled.is_err(), "the download never finishes");
            assert_eq!(net.downloads.load(Ordering::SeqCst), 1);
            let root = app.path().join("steam-bridge/drm/valve-client");
            assert_eq!(names_under(&root), Vec::<String>::new());
            assert!(flights.in_flight_keys().is_empty());
        }

        #[tokio::test]
        async fn the_next_flight_sweeps_what_a_killed_process_left() {
            let app = app_folder();
            let root = app.path().join("steam-bridge/drm/valve-client");
            for name in [".partial-dead01", ".stale-1-2"] {
                fs::create_dir_all(root.join(name).join("out")).expect("a leftover");
            }
            // The partial is a leftover of a process that died long ago; the stale directory's name stamp is ancient.
            backdate(&root.join(".partial-dead01"), Duration::from_secs(7200));
            let net = CountingNet::new(OnDownload::Serve);
            let ready = ensure_valve_client(&net, &ValveClientFlights::new(), app.path())
                .await
                .expect("served");
            assert_eq!(names_under(&root), [ready.manifest_version]);
        }

        #[tokio::test]
        async fn a_fresh_partial_of_another_writer_survives_even_on_a_cache_hit() {
            let app = app_folder();
            let root = app.path().join("steam-bridge/drm/valve-client");
            let net = CountingNet::new(OnDownload::Serve);
            let flights = ValveClientFlights::new();
            // A first call fills the cache, so every call after it is a pure cache hit.
            let first = ensure_valve_client(&net, &flights, app.path())
                .await
                .expect("served");
            let version = first.manifest_version.clone();
            let stale = format!(".stale-{}-{}", std::process::id(), system_clock_ms());
            for name in [".partial-live01", stale.as_str()] {
                fs::create_dir_all(root.join(name).join("out"))
                    .expect("another writer's directory");
            }
            let hit = ensure_valve_client(&net, &flights, app.path())
                .await
                .expect("served from the cache");
            assert_eq!(hit.source, ValveSource::Cache);
            let mut expected = vec![
                ".partial-live01".to_string(),
                stale.clone(),
                version.clone(),
            ];
            expected.sort();
            assert_eq!(
                names_under(&root),
                expected,
                "a fresh directory is never swept"
            );

            backdate(&root.join(".partial-live01"), Duration::from_secs(7200));
            let again = ensure_valve_client(&net, &flights, app.path())
                .await
                .expect("served from the cache");
            assert_eq!(again.source, ValveSource::Cache);
            let mut expected = vec![stale, version];
            expected.sort();
            assert_eq!(
                names_under(&root),
                expected,
                "only the abandoned partial went"
            );
        }

        #[tokio::test]
        async fn a_relative_app_folder_is_refused_before_any_network_call() {
            let net = CountingNet::new(OnDownload::Serve);
            let refused =
                ensure_valve_client(&net, &ValveClientFlights::new(), Path::new("GameLib"))
                    .await
                    .expect_err("no layout");
            assert_eq!(refused.step, DrmStep::ValveFetch);
            assert_eq!(refused.cause, "invalid app folder");
            assert_eq!(net.gets.load(Ordering::SeqCst), 0);
        }
    }
}
