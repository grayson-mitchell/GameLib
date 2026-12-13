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

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gamelib_core::process::BoxFuture;
use gamelib_knownfix::overlay::archive::read_overlay_tar_gz;
use sha2::{Digest, Sha256};

use super::catalogue::{archive_url, lookup, SteamclientLayerEntry};
use super::mode::{drm_step_error, DrmStep, DrmStepError};
use super::paths::{build_drm_paths, steamclient_layer_component_id, DrmPaths};
use crate::clone::build::{random_partial_suffix, system_clock_ms};
use crate::clone::fs::{guarded_remove, hex};
use crate::clone::ports::RunToolPort;
use crate::clone::TOOL_CODESIGN;

/// The whole download is bounded by this (`STEAMCLIENT_LAYER_DOWNLOAD_TIMEOUT_MS`, 300 s).
pub const COMPONENT_DOWNLOAD_TIMEOUT_MS: u64 = 300_000;

/// `codesign --remove-signature` takes at most this long (`CODESIGN_TIMEOUT_MS`, 30 s).
pub const COMPONENT_CODESIGN_TIMEOUT_MS: u64 = 30_000;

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

/// What [`ensure_component`] runs over: its two effect ports and its bounds.
pub struct ComponentCtx<'a> {
    /// The archive's network.
    pub fetch: &'a dyn ComponentFetch,
    /// The one tool port (`codesign`).
    pub tools: &'a dyn RunToolPort,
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
    /// The production bounds over the two ports and the shipped catalogue.
    pub fn new(fetch: &'a dyn ComponentFetch, tools: &'a dyn RunToolPort) -> ComponentCtx<'a> {
        ComponentCtx {
            fetch,
            tools,
            lookup: &catalogue_lookup,
            download_timeout: Duration::from_millis(COMPONENT_DOWNLOAD_TIMEOUT_MS),
            codesign_timeout_ms: COMPONENT_CODESIGN_TIMEOUT_MS,
            on_fetch_start: None,
        }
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

/// `mkdir -p` the component root (`0700`), refuse a link or a file there, and answer whether the component directory already
/// verifies.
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

/// The archive's bytes, within the bound (`downloadBounded`): the cause is the TypeScript's phrase for a timeout and a fixed
/// word of the port for anything else.
async fn download(
    ctx: &ComponentCtx<'_>,
    entry: &SteamclientLayerEntry,
) -> Result<Vec<u8>, String> {
    let fetching = ctx.fetch.get(&archive_url(entry), entry.archive_size);
    match tokio::time::timeout(ctx.download_timeout, fetching).await {
        Ok(Ok(bytes)) => Ok(bytes),
        Ok(Err(word)) => Err(word.to_string()),
        Err(_) => Err(format!(
            "download timed out after {} ms",
            ctx.download_timeout.as_millis()
        )),
    }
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

    if let Some(on_start) = ctx.on_fetch_start {
        on_start();
    }
    let buf = download(ctx, &entry).await.map_err(|why| {
        fail(
            DrmStep::ComponentMissing,
            &format!("download failed: {why}"),
        )
    })?;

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
    install_once(ctx, entry, paths.component_root.clone(), target).await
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
