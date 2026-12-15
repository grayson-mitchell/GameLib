//! The `lsteamclient` component installer (`steamclientLayerInstall.ts`, Phase 56 D-18 / D-02, ported in 97.1-07, D-09).
//!
//! The DRM mode runs a Windows Steam game against a patched `lsteamclient`. GameLib does not bundle it: it is a separately
//! licensed archive published on a GameLib GitHub release, six files fixed by size and sha256 in the catalogue the signed app
//! ships ([`catalogue`](super::catalogue)). This module installs it on demand under
//! `<appFolder>/steam-bridge/drm/component/steamclient-layer-cx<build>/`.
//!
//! **Trust (D-09, T-97.1-23).** Every URL and sum comes from the catalogue entry, never from the host or a profile. The
//! archive is fetched from its release URL (redirects followed, as the overlay installer does: GitHub redirects to its object
//! store, so integrity rests on the pin, not on the host), its size and sha256 are checked against the entry **before**
//! extraction, it is unpacked in process by the strict ustar reader [`read_overlay_tar_gz`] with exactly the six expected names
//! and sizes (T-97.1-24: no `tar` child, no extra entry, no wrong size, a bounded uncompressed total), and every file is
//! re-hashed against the entry on **every** use ([`verify_component_dir`]): there is no cached-is-good shortcut and no
//! trust on first use.
//!
//! **Fail closed.** A failure is a typed [`DrmStepError`]: `component-missing` (no catalogue entry for the build, or the asset
//! could not be fetched) or `component-verify` (anything fetched or cached that does not match). It never panics and a failure
//! installs nothing: the files are written into a `.<id>.partial-<random>` directory (`0700`), verified, and only then renamed
//! onto the component directory, so a component directory is always whole and verified or absent. Unlike the overlay
//! installer, the launch does not continue without the component (D-13).
//!
//! **Single flight and quit (STM-05, T-97.1-26).** Two concurrent [`ensure_component`] calls for one component directory share
//! one install through [`ComponentFlights`], so one fetch. An install that has to fetch holds a `steambridge-drm` registrant of
//! the shutdown registry for exactly its duration (never for a cache hit), races the shutdown token while the archive is in
//! flight and starts nothing once the token is cancelled: a quit answers `component-missing` (`download failed: download
//! aborted`) and leaves no component directory. The staging after the fetch is a few dozen MiB of bounded disk work, not raced, so
//! a directory is only ever whole; the partial directory is removed when the install ends, and an earlier process's leftovers
//! (a kill mid-install) are swept at the head of a later one once they have sat untouched for an hour (`is_abandoned`: the
//! TypeScript `steamclientLayerInstall.ts` shares this directory and these names until 97.3, so a name alone never decides,
//! WR-01).
//!
//! **The `.so` unsign (T-97.1-25).** `lsteamclient.so` is deliberately unsigned, because Wine builtins fail to load once
//! codesigned. After extraction `codesign --remove-signature` runs on it through the clone core's [`RunToolPort`] (one of the
//! five allowlisted programs, the isolated profile, empty stdin), and the set is re-hashed: a `.so` whose bytes changed under
//! the unsign is `component-verify`. The tool must exit 0 within its 30 s bound, as the TypeScript required. (The 97.1-07
//! plan described a further `codesign -dv` "not signed at all" probe and a tolerated "not signed" answer; the TypeScript, which
//! is the recording this port is held to, has neither, so this port has neither.)
//!
//! **Hygiene (T-28-04).** No error cause and no log line carries a URL or a path of this machine: the failure causes are the
//! TypeScript's fixed phrases, a fetch failure is a fixed word of the [`ComponentFetch`] port, and Node's own path-carrying
//! error text (a `mkdir` or `rename` failure) is a fixed phrase here. A `codesign` failure never forwards the tool's stderr.

use std::collections::HashMap;
use std::fs;
use std::future::Future;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::EngineCtx;
use gamelib_engine::fetch::{FetchError, FetchRequest};
use gamelib_knownfix::overlay::archive::read_overlay_tar_gz;
use sha2::{Digest, Sha256};
use tokio::sync::OnceCell;

use super::catalogue::{archive_url, lookup, SteamclientLayerEntry};
use super::mode::{drm_step_error, DrmStep, DrmStepError};
use super::paths::{build_drm_paths, steamclient_layer_component_id, DrmPaths};
use crate::clone::build::{random_partial_suffix, system_clock_ms};
use crate::clone::fs::{guarded_remove, hex, is_abandoned};
use crate::clone::ports::RunToolPort;
use crate::clone::TOOL_CODESIGN;

/// The whole download is bounded by this (`STEAMCLIENT_LAYER_DOWNLOAD_TIMEOUT_MS`, 300 s).
pub const COMPONENT_DOWNLOAD_TIMEOUT_MS: u64 = 300_000;

/// `codesign --remove-signature` takes at most this long (`CODESIGN_TIMEOUT_MS`, 30 s).
pub const COMPONENT_CODESIGN_TIMEOUT_MS: u64 = 30_000;

/// The name an install is registered under with the shutdown registry, for exactly as long as it is in flight.
pub const COMPONENT_REGISTRANT: &str = "steambridge-drm";

/// One archive request takes at most this long, connect and body together; the install's own bound
/// ([`COMPONENT_DOWNLOAD_TIMEOUT_MS`]) is the outer one.
const PROD_REQUEST_TIMEOUT: Duration = Duration::from_secs(300);

/// More than the pinned files may unpack to: the tar's own headers and padding (`EXTRA_UNCOMPRESSED_BYTES`).
const EXTRA_UNCOMPRESSED_BYTES: u64 = 1024 * 1024;

/// The only repository a component is published from (`STEAMCLIENT_LAYER_RELEASE_REPO`).
const RELEASE_REPO: &str = "grayson-mitchell/GameLib";

/// Every download URL starts here (`URL_PREFIX`).
const URL_PREFIX: &str =
    "https://github.com/grayson-mitchell/GameLib/releases/download/steamclient-layer-cx";

// ---------------------------------------------------------------------------------------------
// The fetch port
// ---------------------------------------------------------------------------------------------

/// The component's one network port (`SteamclientLayerArchiveFetch`): GETs the archive at `url`, at most `max_bytes` of it,
/// redirects followed, a status of exactly 200. A failure is a fixed word (`status`, `network`, `oversize`, ...), never a URL
/// or response text; the caller prefixes it `download failed: `.
pub trait ComponentFetch: Send + Sync {
    fn get(&self, url: &str, max_bytes: u64) -> BoxFuture<Result<Vec<u8>, &'static str>>;
}

// ---------------------------------------------------------------------------------------------
// The answer
// ---------------------------------------------------------------------------------------------

/// Where the verified component came from (`source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentSource {
    /// A verified component directory was already there: no network call was made.
    Cache,
    /// The archive was fetched, verified and put in place by this call.
    Download,
}

impl ComponentSource {
    /// `cache` or `download`, the TypeScript's words.
    pub const fn as_str(self) -> &'static str {
        match self {
            ComponentSource::Cache => "cache",
            ComponentSource::Download => "download",
        }
    }
}

/// The six files of the component directory (`SteamclientLayerReady.files`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentFiles {
    pub lsteamclient_dll: PathBuf,
    pub lsteamclient_so: PathBuf,
    pub detour_payload: PathBuf,
    pub helper_exe: PathBuf,
    pub licence: PathBuf,
    pub notice: PathBuf,
}

/// The verified component (`SteamclientLayerReady`): every file in it hashed against the catalogue entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentReady {
    /// `steamclient-layer-cx<build>`.
    pub id: String,
    /// `<appFolder>/steam-bridge/drm/component/<id>`.
    pub dir: PathBuf,
    pub crossover_build: String,
    pub files: ComponentFiles,
    pub source: ComponentSource,
}

fn child(dir: &Path, name: &str) -> PathBuf {
    PathBuf::from(format!("{}/{name}", dir.to_string_lossy()))
}

fn ready_for(entry: &SteamclientLayerEntry, dir: &Path, source: ComponentSource) -> ComponentReady {
    ComponentReady {
        id: entry.id.clone(),
        dir: dir.to_path_buf(),
        crossover_build: entry.crossover_build.clone(),
        files: ComponentFiles {
            lsteamclient_dll: child(dir, "lsteamclient.dll"),
            lsteamclient_so: child(dir, "lsteamclient.so"),
            detour_payload: child(dir, &format!("detour-cx{}.bin", entry.crossover_build)),
            helper_exe: child(dir, "steam.exe"),
            licence: child(dir, "LICENSE.lsteamclient"),
            notice: child(dir, "NOTICE"),
        },
        source,
    }
}

type Answer = Result<ComponentReady, DrmStepError>;

fn fail(step: DrmStep, cause: &str) -> DrmStepError {
    drm_step_error(step, cause)
}

// ---------------------------------------------------------------------------------------------
// The context
// ---------------------------------------------------------------------------------------------

/// The entry pinned for a CrossOver build (`lookupEntry`): production reads the catalogue shipped in the app, a test injects a
/// synthetic one.
pub type EntryLookup<'a> = &'a (dyn Fn(&str) -> Option<SteamclientLayerEntry> + Send + Sync);

fn catalogue_lookup(build: &str) -> Option<SteamclientLayerEntry> {
    lookup(build).cloned()
}

/// What [`ensure_component`] runs over: its two effect ports, the single-flight table, the shutdown registry and its bounds.
pub struct ComponentCtx<'a> {
    /// The archive's network.
    pub fetch: &'a dyn ComponentFetch,
    /// The one tool port (`codesign`).
    pub tools: &'a dyn RunToolPort,
    /// The installs in flight, one per component directory. The setup context owns it (97.1-09 builds it), one per process.
    /// It sees only this process's flights: the TypeScript `steamclientLayerInstall.ts` writes the same directory with the
    /// same names until 97.3, so the sweep of leftovers at the head of an install removes only directories untouched for an
    /// hour, never one by name alone.
    pub flights: &'a ComponentFlights,
    /// The shutdown registry: an install in flight holds a [`COMPONENT_REGISTRANT`] registrant and races its token.
    /// Production is `gamelib_core::shutdown::global()`.
    pub shutdown: &'a Shutdown,
    /// The catalogue: production is [`catalogue::lookup`](super::catalogue::lookup).
    pub lookup: EntryLookup<'a>,
    /// The download bound (300 s).
    pub download_timeout: Duration,
    /// The `codesign` bound in milliseconds (30 s).
    pub codesign_timeout_ms: u64,
    /// Called once, just before the archive is fetched (`onFetchStart`): never for a cache hit. 97.1-09 maps it to its
    /// progress label.
    pub on_fetch_start: Option<&'a (dyn Fn() + Send + Sync)>,
}

impl<'a> ComponentCtx<'a> {
    /// The production bounds over the two ports, the flights, the shutdown registry and the shipped catalogue.
    pub fn new(
        fetch: &'a dyn ComponentFetch,
        tools: &'a dyn RunToolPort,
        flights: &'a ComponentFlights,
        shutdown: &'a Shutdown,
    ) -> ComponentCtx<'a> {
        ComponentCtx {
            fetch,
            tools,
            flights,
            shutdown,
            lookup: &catalogue_lookup,
            download_timeout: Duration::from_millis(COMPONENT_DOWNLOAD_TIMEOUT_MS),
            codesign_timeout_ms: COMPONENT_CODESIGN_TIMEOUT_MS,
            on_fetch_start: None,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Single flight
// ---------------------------------------------------------------------------------------------

type Cell = Arc<OnceCell<Answer>>;

/// The per-component-directory single-flight table (the TypeScript's per-instance `inFlight` map, STM-05): two
/// [`ensure_component`] calls for one target share one install, so one fetch; a settled flight is forgotten, so a later call
/// runs its own (it finds the cache, or retries).
#[derive(Default)]
pub struct ComponentFlights {
    in_flight: Mutex<HashMap<String, Cell>>,
}

/// Removes the leader's entry when the leader's future ends, however it ends (an install cancelled by the shutdown token, or
/// dropped by its caller, leaves no key behind).
struct Leader<'a> {
    flights: &'a ComponentFlights,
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

impl ComponentFlights {
    /// An empty table.
    pub fn new() -> ComponentFlights {
        ComponentFlights::default()
    }

    /// The component directories an install is running for right now.
    pub fn in_flight_keys(&self) -> Vec<String> {
        self.in_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect()
    }

    /// Runs `run` for `key` unless an install for `key` is already running, in which case this call awaits that install's
    /// answer and `run` is never called.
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
// The production fetch
// ---------------------------------------------------------------------------------------------

/// The fixed word of a failed fetch (never the error's own text, which can carry a URL).
fn fetch_word(error: &FetchError) -> &'static str {
    match error {
        FetchError::Network | FetchError::FailedToGetHeaders => "network",
        FetchError::Status(_) => "status",
        FetchError::Aborted => "aborted",
        FetchError::TooLarge => "too-large",
        FetchError::Io => "io",
    }
}

/// The production [`ComponentFetch`]: one `FetchRequest::get` through the engine's fetch seam (`EngineCtx.fetch`, the one TLS
/// provider; redirects followed, as GitHub redirects a release download to its object store). The 5.4 MiB archive is far
/// under `MAX_GET_BODY` (16 MiB), so it is read whole; a body over the caller's cap is `oversize`.
#[derive(Clone)]
pub struct ProdComponentFetch {
    ctx: Arc<EngineCtx>,
}

impl ProdComponentFetch {
    pub fn new(ctx: Arc<EngineCtx>) -> ProdComponentFetch {
        ProdComponentFetch { ctx }
    }
}

impl ComponentFetch for ProdComponentFetch {
    fn get(&self, url: &str, max_bytes: u64) -> BoxFuture<Result<Vec<u8>, &'static str>> {
        let ctx = Arc::clone(&self.ctx);
        let request = FetchRequest::get(url)
            .gamelib_agent(&ctx.app_version)
            .timeout(PROD_REQUEST_TIMEOUT);
        Box::pin(async move {
            let response = ctx.fetch.get(request).await.map_err(|e| fetch_word(&e))?;
            if response.status != 200 {
                return Err("status");
            }
            if response.body.len() as u64 > max_bytes {
                return Err("oversize");
            }
            Ok(response.body)
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Verification
// ---------------------------------------------------------------------------------------------

/// The sha256 of the file at `path`, reading at most `size + 1` bytes and refusing a link (`O_NOFOLLOW`): a file that grew
/// since it was measured is not read to its end. `None` when the file is not exactly `size` bytes or cannot be read.
fn hash_exact(path: &Path, size: u64) -> Option<String> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let file = options.open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0u8; 64 * 1024];
    let mut seen: u64 = 0;
    let mut reader = file.take(size.saturating_add(1));
    loop {
        let n = reader.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        seen += n as u64;
        hasher.update(&chunk[..n]);
    }
    (seen == size).then(|| hex(&hasher.finalize()))
}

/// `verifyComponentDir`: `dir` is a real directory holding exactly the pinned files (no extra, none missing), each a regular
/// file of the pinned size and sha256. Sizes are compared first, so a file of the wrong size is never read to its end. The
/// reason names a catalogue file at most, never a path of this machine.
pub fn verify_component_dir(dir: &Path, entry: &SteamclientLayerEntry) -> Result<(), String> {
    let meta = fs::symlink_metadata(dir).map_err(|_| "component dir is unreadable".to_string())?;
    if !meta.file_type().is_dir() {
        return Err("component dir is not a real directory".to_string());
    }
    let mut want: Vec<&str> = entry.files.iter().map(|f| f.path.as_str()).collect();
    want.sort_unstable();
    let mut have: Vec<String> = fs::read_dir(dir)
        .map_err(|_| "component dir is unreadable".to_string())?
        .map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned()))
        .collect::<Result<_, _>>()
        .map_err(|_| "component dir is unreadable".to_string())?;
    have.sort_unstable();
    if want != have {
        return Err("component dir holds unexpected files".to_string());
    }
    for f in &entry.files {
        let full = child(dir, &f.path);
        let md = fs::symlink_metadata(&full).map_err(|_| format!("{} is unreadable", f.path))?;
        if !md.file_type().is_file() {
            return Err(format!("{} is not a regular file", f.path));
        }
        if md.len() != f.size {
            return Err(format!("{} has the wrong size", f.path));
        }
        match hash_exact(&full, f.size) {
            Some(sha) if sha == f.sha256 => {}
            Some(_) => return Err(format!("{} sha256 mismatch", f.path)),
            None => return Err(format!("{} has the wrong size", f.path)),
        }
    }
    Ok(())
}

fn is_hex64(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The six archive members of a build, in byte order (`steamclientLayerFileNames`).
fn file_names(build: &str) -> Vec<String> {
    let mut names = vec![
        "LICENSE.lsteamclient".to_string(),
        "NOTICE".to_string(),
        format!("detour-cx{build}.bin"),
        "lsteamclient.dll".to_string(),
        "lsteamclient.so".to_string(),
        "steam.exe".to_string(),
    ];
    names.sort_unstable();
    names
}

/// `checkEntry`: why a catalogue entry is not a consistent one for `build`, or `None`. The catalogue is the trust anchor, so an
/// entry that names another build, another repository, a URL off the release path or a file set that is not the six names is
/// refused before anything is fetched.
fn check_entry(entry: &SteamclientLayerEntry, build: &str, component_id: &str) -> Option<String> {
    if entry.id != component_id {
        return Some("id does not match the component id".to_string());
    }
    if entry.crossover_build != build {
        return Some("build does not match".to_string());
    }
    if entry.release.tag != component_id {
        return Some("release tag does not match".to_string());
    }
    if entry.release.repo != RELEASE_REPO {
        return Some("release repo is not the GameLib repo".to_string());
    }
    if !archive_url(entry).starts_with(URL_PREFIX) {
        return Some("download URL is outside the GameLib release path".to_string());
    }
    let mut paths: Vec<&str> = entry.files.iter().map(|f| f.path.as_str()).collect();
    paths.sort_unstable();
    if paths != file_names(build) {
        return Some("file set is not the six-name component set".to_string());
    }
    for f in &entry.files {
        if !is_hex64(&f.sha256) {
            return Some(format!("{} sha256 is malformed", f.path));
        }
        if f.size == 0 {
            return Some(format!("{} size is malformed", f.path));
        }
    }
    if !is_hex64(&entry.archive_sha256) {
        return Some("archive sha256 is malformed".to_string());
    }
    if entry.archive_size == 0 {
        return Some("archive size is malformed".to_string());
    }
    None
}

// ---------------------------------------------------------------------------------------------
// The disk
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

/// A new file (`wx`), mode `0644`.
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o644);
    }
    options.open(path)?.write_all(bytes)
}

/// `EEXIST` or `ENOTEMPTY` (a directory rename onto a directory that is not empty): another install of the component won.
fn target_already_there(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::AlreadyExists
        || matches!(e.raw_os_error(), Some(17 | 39 | 66 | 145 | 183))
}

/// The `.<id>.partial-<random>` directory one install fills: removed when it goes out of scope unless it was renamed onto the
/// component directory (an install that failed or was dropped leaves nothing a verify would read).
struct Partial {
    root: PathBuf,
    dir: PathBuf,
    armed: bool,
}

impl Partial {
    /// `mkdtemp(<root>/.<id>.partial-)`, `0700`.
    fn create(root: &Path, id: &str) -> std::io::Result<Partial> {
        let mut last = None;
        for _ in 0..8 {
            let dir = child(root, &format!(".{id}.partial-{}", random_partial_suffix()));
            match make_private_dir(&dir, false) {
                Ok(()) => {
                    return Ok(Partial {
                        root: root.to_path_buf(),
                        dir,
                        armed: true,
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
        if self.armed {
            let _ = guarded_remove(&self.root.to_string_lossy(), &self.dir.to_string_lossy());
        }
    }
}

fn blocking_failed() -> DrmStepError {
    fail(DrmStep::ComponentVerify, "install task failed")
}

/// What the install needs once the component root exists, and whether a verified component is already there.
struct Prepared {
    cached: bool,
}

/// Removes the `.<id>.partial-*` and `.<id>.stale-*` directories an earlier process left under `root` (it was killed
/// mid-install, or mid-swap), but only those [`is_abandoned`] says nothing has touched for an hour (WR-01, T-97.1-48).
/// Run at the head of an install, before the cache check. This process runs one install per component, but the TypeScript
/// `steamclientLayerInstall.ts` shares this directory and these names until 97.3 and the flight table cannot see it, so a
/// name alone never decides; a directory of any other name, and any other component's leftovers, stay.
fn sweep_leftovers(root: &Path, id: &str) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let partial = format!(".{id}.partial-");
    let stale = format!(".{id}.stale-");
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if (name.starts_with(&partial) || name.starts_with(&stale)) && is_abandoned(&entry.path()) {
            let _ = guarded_remove(&root.to_string_lossy(), &entry.path().to_string_lossy());
        }
    }
}

/// `mkdir -p` the component root (`0700`), refuse a link or a file there, sweep what an earlier process left, and answer
/// whether the component directory already verifies.
fn prepare(
    root: &Path,
    entry: &SteamclientLayerEntry,
    target: &Path,
) -> Result<Prepared, DrmStepError> {
    let unusable = || {
        fail(
            DrmStep::ComponentVerify,
            "component directory could not be prepared",
        )
    };
    make_private_dir(root, true)
        .or_else(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                Ok(())
            } else {
                Err(e)
            }
        })
        .map_err(|_| unusable())?;
    let meta = fs::symlink_metadata(root).map_err(|_| unusable())?;
    if !meta.file_type().is_dir() {
        return Err(fail(
            DrmStep::ComponentVerify,
            "component root is not a real directory",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root, fs::Permissions::from_mode(0o700)).map_err(|_| unusable())?;
    }
    sweep_leftovers(root, &entry.id);
    Ok(Prepared {
        cached: verify_component_dir(target, entry).is_ok(),
    })
}

/// The archive in memory to a verified partial directory: size and sha256 against the pin, the strict unpack, the six files
/// written (`create_new`, `0644`) and re-hashed.
fn stage_files(
    entry: &SteamclientLayerEntry,
    buf: &[u8],
    root: &Path,
) -> Result<Partial, DrmStepError> {
    let verify = |cause: &str| fail(DrmStep::ComponentVerify, cause);
    if buf.len() as u64 != entry.archive_size {
        return Err(verify(&format!(
            "archive size {} does not match the pinned {}",
            buf.len(),
            entry.archive_size
        )));
    }
    if hex(&Sha256::digest(buf)) != entry.archive_sha256 {
        return Err(verify("archive sha256 does not match the pin"));
    }
    let expected: Vec<(String, u64)> = entry
        .files
        .iter()
        .map(|f| (f.path.clone(), f.size))
        .collect();
    let total = entry
        .files
        .iter()
        .fold(0u64, |n, f| n.saturating_add(f.size));
    let files = read_overlay_tar_gz(
        buf,
        &expected,
        total.saturating_add(EXTRA_UNCOMPRESSED_BYTES),
    )
    .map_err(|e| verify(&format!("archive: {e}")))?;

    let partial = Partial::create(root, &entry.id)
        .map_err(|_| verify("component files could not be written"))?;
    for (name, data) in &files {
        write_new(&child(&partial.dir, name), data)
            .map_err(|_| verify("component files could not be written"))?;
    }
    verify_component_dir(&partial.dir, entry)
        .map_err(|why| verify(&format!("extracted files failed verification: {why}")))?;
    Ok(partial)
}

/// Puts the verified partial onto the component directory: a component already there is moved to
/// `.<id>.stale-<pid>-<ms>` first and removed afterwards, and a rename that loses to another install which verifies is
/// answered as that install.
fn swap_in(
    entry: &SteamclientLayerEntry,
    root: &Path,
    target: &Path,
    partial: &mut Partial,
) -> Result<(), DrmStepError> {
    let unplaced = || {
        fail(
            DrmStep::ComponentVerify,
            "component directory could not be put in place",
        )
    };
    let mut stale: Option<PathBuf> = None;
    match fs::symlink_metadata(target) {
        Ok(_) => {
            let moved = child(
                root,
                &format!(
                    ".{}.stale-{}-{}",
                    entry.id,
                    std::process::id(),
                    system_clock_ms()
                ),
            );
            fs::rename(target, &moved).map_err(|_| unplaced())?;
            stale = Some(moved);
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(unplaced()),
    }
    let outcome = match fs::rename(&partial.dir, target) {
        Ok(()) => {
            partial.armed = false;
            Ok(())
        }
        Err(e) if target_already_there(&e) && verify_component_dir(target, entry).is_ok() => Ok(()),
        Err(_) => Err(unplaced()),
    };
    if let Some(stale) = stale {
        let _ = guarded_remove(&root.to_string_lossy(), &stale.to_string_lossy());
    }
    outcome
}

// ---------------------------------------------------------------------------------------------
// The install
// ---------------------------------------------------------------------------------------------

/// The cause of an install the shutdown token ended (the TypeScript's abort phrase).
const ABORTED: &str = "download aborted";

/// The archive's bytes, within the bound and the shutdown token (`downloadBounded`): the cause is the TypeScript's phrase for a
/// timeout or an abort and a fixed word of the port for anything else.
async fn download(
    ctx: &ComponentCtx<'_>,
    token: &tokio_util::sync::CancellationToken,
    entry: &SteamclientLayerEntry,
) -> Result<Vec<u8>, String> {
    let fetching = ctx.fetch.get(&archive_url(entry), entry.archive_size);
    tokio::select! {
        biased;
        () = token.cancelled() => Err(ABORTED.to_string()),
        done = tokio::time::timeout(ctx.download_timeout, fetching) => match done {
            Ok(Ok(bytes)) => Ok(bytes),
            Ok(Err(word)) => Err(word.to_string()),
            Err(_) => Err(format!(
                "download timed out after {} ms",
                ctx.download_timeout.as_millis()
            )),
        },
    }
}

fn aborted() -> DrmStepError {
    fail(
        DrmStep::ComponentMissing,
        &format!("download failed: {ABORTED}"),
    )
}

/// `installOnce`: a verified cache is answered as it is; otherwise one fetch, the pins, the strict unpack, the unsign and the
/// swap.
async fn install_once(
    ctx: &ComponentCtx<'_>,
    entry: SteamclientLayerEntry,
    root: PathBuf,
    target: PathBuf,
) -> Answer {
    let prepared = {
        let (entry, root, target) = (entry.clone(), root.clone(), target.clone());
        tokio::task::spawn_blocking(move || prepare(&root, &entry, &target))
            .await
            .map_err(|_| blocking_failed())??
    };
    if prepared.cached {
        return Ok(ready_for(&entry, &target, ComponentSource::Cache));
    }

    // The install is in flight from here to its answer, and no longer: a cache hit holds nothing, and a registrant held past
    // the work would make exit wait for nothing. Once shutdown has started no new work begins.
    let _registrant = ctx.shutdown.register(COMPONENT_REGISTRANT);
    let token = ctx.shutdown.token();
    if token.is_cancelled() {
        return Err(aborted());
    }
    if let Some(on_start) = ctx.on_fetch_start {
        on_start();
    }
    let buf = download(ctx, &token, &entry).await.map_err(|why| {
        fail(
            DrmStep::ComponentMissing,
            &format!("download failed: {why}"),
        )
    })?;
    // The staging that follows is bounded disk work on a few dozen MiB: it is not raced, so a quit never leaves a
    // half-written directory, but nothing new starts once the quit has.
    if token.is_cancelled() {
        return Err(aborted());
    }

    let mut partial = {
        let (entry, root) = (entry.clone(), root.clone());
        tokio::task::spawn_blocking(move || stage_files(&entry, &buf, &root))
            .await
            .map_err(|_| blocking_failed())??
    };

    let so = child(&partial.dir, "lsteamclient.so");
    let signed = ctx
        .tools
        .run(
            TOOL_CODESIGN,
            vec![
                "--remove-signature".to_string(),
                so.to_string_lossy().into_owned(),
            ],
            ctx.codesign_timeout_ms,
            None,
        )
        .await;
    if signed.timed_out || signed.code != Some(0) {
        let why = if signed.timed_out {
            "timed out".to_string()
        } else {
            format!(
                "exit {}",
                signed
                    .code
                    .map_or_else(|| "null".to_string(), |c| c.to_string())
            )
        };
        return Err(fail(
            DrmStep::ComponentVerify,
            &format!("codesign --remove-signature failed: {why}"),
        ));
    }

    let swapped = {
        let (entry, root, target) = (entry.clone(), root.clone(), target.clone());
        tokio::task::spawn_blocking(move || {
            if verify_component_dir(&partial.dir, &entry).is_err() {
                return Err(fail(
                    DrmStep::ComponentVerify,
                    "lsteamclient.so changed after signature removal",
                ));
            }
            swap_in(&entry, &root, &target, &mut partial)
        })
        .await
        .map_err(|_| blocking_failed())?
    };
    swapped?;
    log::info!("steamclient-layer: {} downloaded and verified", entry.id);
    Ok(ready_for(&entry, &target, ComponentSource::Download))
}

/// `resolveComponent`: the checks before any disk or network work, then [`install_once`].
async fn resolve(ctx: &ComponentCtx<'_>, build: &str, paths: &DrmPaths) -> Answer {
    let Some(id) = steamclient_layer_component_id(build) else {
        return Err(fail(DrmStep::ComponentMissing, "invalid CrossOver build"));
    };
    let Some(entry) = (ctx.lookup)(build) else {
        return Err(fail(
            DrmStep::ComponentMissing,
            &format!("no steamclient-layer component for CrossOver {build}"),
        ));
    };
    if let Some(bad) = check_entry(&entry, build, &id) {
        return Err(fail(
            DrmStep::ComponentVerify,
            &format!("catalogue entry inconsistent: {bad}"),
        ));
    }
    let Some(target) = paths.component_dir(&id) else {
        return Err(fail(DrmStep::ComponentMissing, "invalid component id"));
    };
    let root = paths.component_root.clone();
    let key = target.to_string_lossy().into_owned();
    ctx.flights
        .share(&key, move || install_once(ctx, entry, root, target))
        .await
}

/// `ensureSteamclientLayerComponent`: installs or verifies the pinned component for `build`. Every failure is a step error,
/// `component-missing` or `component-verify`, with a fixed cause: it never panics and a failure installs nothing.
pub async fn ensure_component(
    ctx: &ComponentCtx<'_>,
    build: &str,
    paths: &DrmPaths,
) -> Result<ComponentReady, DrmStepError> {
    let answer = resolve(ctx, build, paths).await;
    if let Err(e) = &answer {
        log::warn!("steamclient-layer: {} {}", e.step.as_str(), e.cause);
    }
    answer
}

/// [`ensure_component`] for an app folder that has not been through [`build_drm_paths`] yet: a folder that is empty, not
/// absolute or holds a control character is `component-missing` with the TypeScript's `invalid app folder`.
pub async fn ensure_for_app_folder(
    ctx: &ComponentCtx<'_>,
    build: &str,
    app_folder: &Path,
) -> Result<ComponentReady, DrmStepError> {
    let Some(paths) = build_drm_paths(app_folder) else {
        let error = fail(DrmStep::ComponentMissing, "invalid app folder");
        log::warn!("steamclient-layer: {} {}", error.step.as_str(), error.cause);
        return Err(error);
    };
    ensure_component(ctx, build, &paths).await
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use gamelib_core::clock::SystemClock;
    use gamelib_engine::ctx::{EnginePaths, Platform};
    use gamelib_engine::fetch::{DownloadOutcome, Fetch, FetchFuture, FetchResponse, Progress};
    use gamelib_knownfix::overlay::archive::{build_overlay_tar_gz, OverlayArchiveFile};
    use tokio::sync::Notify;
    use tokio_util::sync::CancellationToken;

    use super::*;
    use crate::clone::fs::backdate;
    use crate::clone::ports::ToolRun;
    use crate::drm::catalogue::{SteamclientLayerFile, SteamclientLayerLicence};

    const BUILD: &str = "26.3.0.39832";
    const ID: &str = "steamclient-layer-cx26.3.0.39832";

    /// The synthetic component: six tiny files, the archive of them and the catalogue entry that pins both.
    fn component() -> (SteamclientLayerEntry, Vec<u8>) {
        let base = lookup(BUILD).expect("the build is pinned").clone();
        let files: Vec<OverlayArchiveFile> = file_names(BUILD)
            .into_iter()
            .map(|path| OverlayArchiveFile {
                data: format!("synthetic {path}").into_bytes(),
                path,
            })
            .collect();
        let archive = build_overlay_tar_gz(&files).expect("the archive builds");
        let entry = SteamclientLayerEntry {
            files: files
                .iter()
                .map(|f| SteamclientLayerFile {
                    path: f.path.clone(),
                    sha256: hex(&Sha256::digest(&f.data)),
                    size: f.data.len() as u64,
                    licence: SteamclientLayerLicence::LicenceText,
                })
                .collect(),
            archive_sha256: hex(&Sha256::digest(&archive)),
            archive_size: archive.len() as u64,
            ..base
        };
        (entry, archive)
    }

    /// A fetch that counts its calls and can wait on a gate, or never answer.
    struct CountingFetch {
        archive: Vec<u8>,
        calls: AtomicUsize,
        started: Arc<Notify>,
        gate: Option<Arc<Notify>>,
        hang: bool,
    }

    impl CountingFetch {
        fn new(archive: Vec<u8>) -> CountingFetch {
            CountingFetch {
                archive,
                calls: AtomicUsize::new(0),
                started: Arc::new(Notify::new()),
                gate: None,
                hang: false,
            }
        }

        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    impl ComponentFetch for CountingFetch {
        fn get(&self, _url: &str, _max_bytes: u64) -> BoxFuture<Result<Vec<u8>, &'static str>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.started.notify_one();
            let (hang, archive, gate) = (self.hang, self.archive.clone(), self.gate.clone());
            Box::pin(async move {
                if hang {
                    std::future::pending::<()>().await;
                }
                if let Some(gate) = gate {
                    gate.notified().await;
                }
                Ok(archive)
            })
        }
    }

    #[derive(Default)]
    struct CountingTools {
        runs: AtomicUsize,
    }

    impl RunToolPort for CountingTools {
        fn run(
            &self,
            _tool: &str,
            _args: Vec<String>,
            _timeout_ms: u64,
            _cancel_id: Option<String>,
        ) -> BoxFuture<ToolRun> {
            self.runs.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { ToolRun::done("") })
        }
    }

    fn paths_of(dir: &tempfile::TempDir) -> DrmPaths {
        build_drm_paths(&dir.path().join("GameLib")).expect("an absolute app folder")
    }

    fn component_dir(paths: &DrmPaths) -> PathBuf {
        paths.component_dir(ID).expect("a component dir")
    }

    #[tokio::test]
    async fn two_concurrent_calls_for_one_target_share_one_fetch() {
        let (entry, archive) = component();
        let gate = Arc::new(Notify::new());
        let mut fetch = CountingFetch::new(archive);
        fetch.gate = Some(Arc::clone(&gate));
        let tools = CountingTools::default();
        let flights = ComponentFlights::new();
        let shutdown = Shutdown::new();
        let dir = tempfile::tempdir().expect("a temp dir");
        let paths = paths_of(&dir);
        let lookup = |_: &str| Some(entry.clone());
        let mut ctx = ComponentCtx::new(&fetch, &tools, &flights, &shutdown);
        ctx.lookup = &lookup;

        let first = ensure_component(&ctx, BUILD, &paths);
        let second = ensure_component(&ctx, BUILD, &paths);
        let release = async {
            fetch.started.notified().await;
            // Both calls are in by now: one leads the flight, the other waits on it.
            tokio::time::sleep(Duration::from_millis(30)).await;
            assert_eq!(flights.in_flight_keys().len(), 1);
            gate.notify_one();
        };
        let (a, b, ()) = tokio::join!(first, second, release);
        let (a, b) = (
            a.expect("the first installs"),
            b.expect("the second shares"),
        );
        assert_eq!(a, b, "one flight, one answer");
        assert_eq!(a.source, ComponentSource::Download);
        assert_eq!(fetch.calls(), 1, "one fetch for two calls");
        assert_eq!(tools.runs.load(Ordering::SeqCst), 1, "one unsign");
        assert!(
            flights.in_flight_keys().is_empty(),
            "a settled flight is forgotten"
        );
        assert!(verify_component_dir(&component_dir(&paths), &entry).is_ok());
    }

    #[tokio::test]
    async fn a_quit_mid_fetch_answers_aborted_holds_the_registrant_and_leaves_no_component_dir() {
        let (entry, archive) = component();
        let mut fetch = CountingFetch::new(archive);
        fetch.hang = true;
        let tools = CountingTools::default();
        let flights = ComponentFlights::new();
        let shutdown = Shutdown::new();
        let dir = tempfile::tempdir().expect("a temp dir");
        let paths = paths_of(&dir);
        let lookup = |_: &str| Some(entry.clone());
        let mut ctx = ComponentCtx::new(&fetch, &tools, &flights, &shutdown);
        ctx.lookup = &lookup;

        let install = ensure_component(&ctx, BUILD, &paths);
        let quit = async {
            fetch.started.notified().await;
            // The registry names the install while it is in flight; draining cancels the token as a quit does.
            shutdown.drain(Duration::ZERO)
        };
        let (answer, held) = tokio::join!(install, quit);
        assert_eq!(held, [COMPONENT_REGISTRANT], "the install was registered");
        let error = answer.expect_err("a quit ends the install");
        assert_eq!(error.step, DrmStep::ComponentMissing);
        assert_eq!(error.cause, "download failed: download aborted");
        assert_eq!(tools.runs.load(Ordering::SeqCst), 0, "nothing was unsigned");
        assert!(
            fs::symlink_metadata(component_dir(&paths)).is_err(),
            "no component dir"
        );
        let leftovers: Vec<String> = fs::read_dir(&paths.component_root)
            .expect("the component root exists")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(leftovers.is_empty(), "no partial: {leftovers:?}");
        assert!(
            shutdown.drain(Duration::ZERO).is_empty(),
            "the registrant went with the install"
        );
        assert!(flights.in_flight_keys().is_empty());
    }

    #[tokio::test]
    async fn once_shutdown_has_started_a_miss_begins_no_work_but_a_cache_hit_still_answers() {
        let (entry, archive) = component();
        let fetch = CountingFetch::new(archive);
        let tools = CountingTools::default();
        let flights = ComponentFlights::new();
        let shutdown = Shutdown::new();
        let dir = tempfile::tempdir().expect("a temp dir");
        let paths = paths_of(&dir);
        let lookup = |_: &str| Some(entry.clone());
        let mut ctx = ComponentCtx::new(&fetch, &tools, &flights, &shutdown);
        ctx.lookup = &lookup;

        shutdown.drain(Duration::ZERO);
        let refused = ensure_component(&ctx, BUILD, &paths)
            .await
            .expect_err("a miss after the quit is refused");
        assert_eq!(refused.step, DrmStep::ComponentMissing);
        assert_eq!(refused.cause, "download failed: download aborted");
        assert_eq!(fetch.calls(), 0);
        assert!(fs::symlink_metadata(component_dir(&paths)).is_err());

        // The same component, installed before the quit, is still answered from the cache.
        let before = Shutdown::new();
        let mut early = ComponentCtx::new(&fetch, &tools, &flights, &before);
        early.lookup = &lookup;
        ensure_component(&early, BUILD, &paths)
            .await
            .expect("installs before the quit");
        assert_eq!(fetch.calls(), 1);
        let cached = ensure_component(&ctx, BUILD, &paths)
            .await
            .expect("a cache hit needs no new work");
        assert_eq!(cached.source, ComponentSource::Cache);
        assert_eq!(fetch.calls(), 1, "no second fetch");
    }

    #[tokio::test]
    async fn a_cache_hit_holds_no_registrant() {
        let (entry, archive) = component();
        let fetch = CountingFetch::new(archive);
        let tools = CountingTools::default();
        let flights = ComponentFlights::new();
        let shutdown = Shutdown::new();
        let dir = tempfile::tempdir().expect("a temp dir");
        let paths = paths_of(&dir);
        let lookup = |_: &str| Some(entry.clone());
        let mut ctx = ComponentCtx::new(&fetch, &tools, &flights, &shutdown);
        ctx.lookup = &lookup;
        ensure_component(&ctx, BUILD, &paths)
            .await
            .expect("installs");
        let again = ensure_component(&ctx, BUILD, &paths).await.expect("cached");
        assert_eq!(again.source, ComponentSource::Cache);
        // A registrant held by a finished call would still be named here: the budget is zero, so nothing waits.
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test]
    async fn a_download_that_overruns_its_bound_is_component_missing_and_leaves_nothing() {
        let (entry, archive) = component();
        let mut fetch = CountingFetch::new(archive);
        fetch.hang = true;
        let tools = CountingTools::default();
        let flights = ComponentFlights::new();
        let shutdown = Shutdown::new();
        let dir = tempfile::tempdir().expect("a temp dir");
        let paths = paths_of(&dir);
        let lookup = |_: &str| Some(entry.clone());
        let mut ctx = ComponentCtx::new(&fetch, &tools, &flights, &shutdown);
        ctx.lookup = &lookup;
        ctx.download_timeout = Duration::from_millis(30);
        let error = ensure_component(&ctx, BUILD, &paths)
            .await
            .expect_err("the bound ends the download");
        assert_eq!(error.step, DrmStep::ComponentMissing);
        assert_eq!(
            error.cause,
            "download failed: download timed out after 30 ms"
        );
        assert!(fs::symlink_metadata(component_dir(&paths)).is_err());
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test]
    async fn the_next_install_removes_what_a_killed_one_left_and_only_that() {
        let (entry, archive) = component();
        let fetch = CountingFetch::new(archive);
        let tools = CountingTools::default();
        let flights = ComponentFlights::new();
        let shutdown = Shutdown::new();
        let dir = tempfile::tempdir().expect("a temp dir");
        let paths = paths_of(&dir);
        fs::create_dir_all(&paths.component_root).expect("the component root");
        let partial = paths.component_root.join(format!(".{ID}.partial-abc123"));
        let stale = paths.component_root.join(format!(".{ID}.stale-4242-1"));
        let other = paths
            .component_root
            .join(".steamclient-layer-cx1.2.3.partial-xyz789");
        for left in [&partial, &stale, &other] {
            fs::create_dir_all(left).expect("a leftover");
            fs::write(left.join("lsteamclient.so"), "half").expect("a leftover file");
        }
        // The partial is a leftover of a process that died long ago (the stale name's stamp is ancient already).
        backdate(&partial, Duration::from_secs(7200));
        let lookup = |_: &str| Some(entry.clone());
        let mut ctx = ComponentCtx::new(&fetch, &tools, &flights, &shutdown);
        ctx.lookup = &lookup;
        ensure_component(&ctx, BUILD, &paths)
            .await
            .expect("installs");
        assert!(fs::symlink_metadata(&partial).is_err(), "the partial went");
        assert!(fs::symlink_metadata(&stale).is_err(), "the stale went");
        assert!(
            fs::symlink_metadata(&other).is_ok(),
            "another component's leftovers are not this install's to remove"
        );
    }

    #[tokio::test]
    async fn a_fresh_partial_of_another_writer_survives_even_on_a_cache_hit() {
        let (entry, archive) = component();
        let fetch = CountingFetch::new(archive);
        let tools = CountingTools::default();
        let flights = ComponentFlights::new();
        let shutdown = Shutdown::new();
        let dir = tempfile::tempdir().expect("a temp dir");
        let paths = paths_of(&dir);
        let lookup = |_: &str| Some(entry.clone());
        let mut ctx = ComponentCtx::new(&fetch, &tools, &flights, &shutdown);
        ctx.lookup = &lookup;
        ensure_component(&ctx, BUILD, &paths)
            .await
            .expect("installs");
        let partial = paths.component_root.join(format!(".{ID}.partial-live01"));
        let stale = paths.component_root.join(format!(
            ".{ID}.stale-{}-{}",
            std::process::id(),
            system_clock_ms()
        ));
        let other = paths
            .component_root
            .join(".steamclient-layer-cx1.2.3.partial-xyz789");
        for left in [&partial, &stale, &other] {
            fs::create_dir_all(left).expect("another writer's directory");
        }
        let hit = ensure_component(&ctx, BUILD, &paths)
            .await
            .expect("a cache hit");
        assert_eq!(hit.source, ComponentSource::Cache);
        for left in [&partial, &stale, &other] {
            assert!(
                fs::symlink_metadata(left).is_ok(),
                "a fresh directory is never swept: {left:?}"
            );
        }

        backdate(&partial, Duration::from_secs(7200));
        let again = ensure_component(&ctx, BUILD, &paths)
            .await
            .expect("a cache hit");
        assert_eq!(again.source, ComponentSource::Cache);
        assert!(fs::symlink_metadata(&partial).is_err(), "the old one went");
        assert!(fs::symlink_metadata(&stale).is_ok());
        assert!(fs::symlink_metadata(&other).is_ok());
        assert_eq!(fetch.calls(), 1, "only the first call fetched");
    }

    #[cfg(unix)]
    #[test]
    fn a_component_dir_with_a_link_in_place_of_a_file_does_not_verify() {
        let (entry, _) = component();
        let dir = tempfile::tempdir().expect("a temp dir");
        let target = dir.path().join("component");
        fs::create_dir(&target).expect("the component dir");
        for f in &entry.files {
            fs::write(target.join(&f.path), format!("synthetic {}", f.path)).expect("a file");
        }
        assert_eq!(verify_component_dir(&target, &entry), Ok(()));
        fs::remove_file(target.join("steam.exe")).expect("remove a file");
        std::os::unix::fs::symlink(target.join("NOTICE"), target.join("steam.exe"))
            .expect("link a file");
        assert!(verify_component_dir(&target, &entry).is_err());
        // A directory that is itself a link does not verify either.
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&target, &link).expect("link the dir");
        assert_eq!(
            verify_component_dir(&link, &entry),
            Err("component dir is not a real directory".to_string())
        );
    }

    // -----------------------------------------------------------------------------------------
    // The production fetch
    // -----------------------------------------------------------------------------------------

    /// A [`Fetch`] that answers from a script and keeps every request it was given.
    #[derive(Default)]
    struct ScriptedFetch {
        answers: Mutex<VecDeque<Result<FetchResponse, FetchError>>>,
        seen: Mutex<Vec<FetchRequest>>,
    }

    impl Fetch for ScriptedFetch {
        fn get(&self, req: FetchRequest) -> FetchFuture<'_, Result<FetchResponse, FetchError>> {
            self.seen.lock().unwrap().push(req);
            let answer = self
                .answers
                .lock()
                .unwrap()
                .pop_front()
                .expect("a scripted answer");
            Box::pin(async move { answer })
        }

        fn download<'a>(
            &'a self,
            _req: FetchRequest,
            _dest: &'a Path,
            _progress: &'a (dyn Fn(Progress) + Send + Sync),
            _cancel: CancellationToken,
        ) -> FetchFuture<'a, Result<DownloadOutcome, FetchError>> {
            Box::pin(async { Err(FetchError::Io) })
        }
    }

    fn engine_with(fetch: Arc<ScriptedFetch>) -> Arc<EngineCtx> {
        let root = std::env::temp_dir();
        Arc::new(
            EngineCtx::new(
                Arc::new(gamelib_store::host::StoreHost::new()),
                Arc::new(SystemClock),
                Platform::Linux,
                EnginePaths {
                    app_folder: root.clone(),
                    user_data: root.clone(),
                    tools_path: root.join("tools"),
                    user_home: root.join("home"),
                    temp: root.join("temp"),
                },
                Shutdown::new(),
            )
            .with_fetch(fetch),
        )
    }

    fn answered(status: u16, body: &[u8]) -> Result<FetchResponse, FetchError> {
        Ok(FetchResponse {
            status,
            headers: Vec::new(),
            body: body.to_vec(),
        })
    }

    #[tokio::test]
    async fn the_production_fetch_sends_one_get_per_call_for_the_catalogue_url_and_words_every_failure(
    ) {
        let (entry, _) = component();
        let url = archive_url(&entry);
        let scripted = Arc::new(ScriptedFetch::default());
        let prod = ProdComponentFetch::new(engine_with(Arc::clone(&scripted)));
        {
            let mut answers = scripted.answers.lock().unwrap();
            answers.push_back(answered(200, b"archive"));
            answers.push_back(answered(404, b"not found"));
            answers.push_back(answered(200, b"0123456789"));
            answers.push_back(Err(FetchError::TooLarge));
            answers.push_back(Err(FetchError::Network));
            answers.push_back(Err(FetchError::Aborted));
        }
        assert_eq!(prod.get(&url, 100).await, Ok(b"archive".to_vec()));
        assert_eq!(prod.get(&url, 100).await, Err("status"));
        assert_eq!(prod.get(&url, 9).await, Err("oversize"));
        assert_eq!(prod.get(&url, 100).await, Err("too-large"));
        assert_eq!(prod.get(&url, 100).await, Err("network"));
        assert_eq!(prod.get(&url, 100).await, Err("aborted"));
        let seen = scripted.seen.lock().unwrap();
        assert_eq!(seen.len(), 6, "one request per call");
        for request in seen.iter() {
            assert_eq!(request.url, url);
            assert!(request.follow_redirects, "GitHub redirects a release URL");
            assert!(request.body.is_none());
            assert!(request
                .headers
                .iter()
                .any(|(name, value)| name == "User-Agent" && value.starts_with("GameLib/")));
        }
    }

    #[test]
    fn every_fetch_failure_is_a_fixed_word_with_no_url_or_path_in_its_cause() {
        for error in [
            FetchError::Network,
            FetchError::Status(404),
            FetchError::FailedToGetHeaders,
            FetchError::Aborted,
            FetchError::TooLarge,
            FetchError::Io,
        ] {
            let cause = format!("download failed: {}", fetch_word(&error));
            assert!(!cause.contains("http") && !cause.contains('/'), "{cause}");
        }
    }
}
