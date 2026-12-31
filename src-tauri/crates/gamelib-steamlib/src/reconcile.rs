//! The boot hydration's reconcile, the focus and after-Refresh install-state diff, and the one-shot
//! uninstall observation (Phase 89, D-13, D-21).
//!
//! # What runs when
//!
//! [`Owner::open`] serves the persisted store at once, so the library's first render waits for nothing
//! (and rewrites the stale art URLs, `owner.rs`). A reconcile corrects it afterwards:
//!
//! - [`ReconcileMode::Boot`]: the `init()` resume surface (a breadcrumb whose install finished on disk is
//!   cleared, an interrupted install is marked `steamResumePending` and announced once, and a marker that
//!   nothing on disk backs is cleared: the persisted marker outlives its manifest, so the surface needs its
//!   second half; an unanswered scan clears nothing), then the install-state diff. Today's TS boot runs no diff; it first runs at the first window focus. Running it
//!   once at boot is assumption A6, the named delta `boot-runs-install-diff`.
//! - [`ReconcileMode::Focus`] and [`ReconcileMode::AfterRefresh`]: the diff only (`refreshInstallState`),
//!   the second limited to the appIds a Refresh inserted.
//!
//! The diff's clear keeps the resume marker where a native manifest exists but is not fully installed: it
//! writes `install: {steamResumePending: true}` there and `install: {}` otherwise, so the offer the boot
//! surface has just announced survives the diff that runs after it (the delta
//! `reconcile-clear-keeps-the-resume-marker`, quick 261204-wqi).
//! - [`ReconcileMode::RestoreLocal`]: every entry is pushed as it is held, then the diff
//!   (`restoreLocalSteamLibrary`). Nothing else pushes the whole library: the renderer hydrates from the
//!   store (Pitfall 10).
//!
//! A correction is an ordinary install-group op, so a pass that finds nothing to change moves no `rev`,
//! pushes nothing and writes nothing.
//!
//! A pass lists its entries, then reads the disk, then writes. An entry whose install state something else wrote
//! in between (a poll, a Move, a Refresh) is left as it is: that writer knows more than the reading, and a later
//! pass decides.
//!
//! # The bound (D-21, Rust shutdown contract rule 4)
//!
//! A reconcile holds a `global()` registrant while it runs and no longer, watches the shutdown token, and
//! gives up at [`RECONCILE_BOUND_MS`]. Each root is one blocking read on the blocking pool, awaited against
//! the deadline and the token, so a root that stalls (a network share, a dead mount) costs the bound and
//! never the exit: the abandoned read finishes on its own thread, holding nothing.
//!
//! A pass that stops early applies what it has. An entry is decided from the roots in precedence order
//! (native, then the Phase 17 bottle, then a bridge bottle; a bridge-authoritative title looks at the
//! bridge only), so an entry whose answer comes from a root that was read is corrected, and an entry whose
//! answer would need a root that was not read is left as it is. A read that fails (the library list
//! cannot be read, WR-01 of the 75 review) skips the whole pass: a failed scan says nothing about what is
//! installed.
//!
//! # Roots
//!
//! `roots` comes from the caller per call, as the polls' do (`pollRootsFor`): Rust cannot resolve the
//! TS-owned bottle config yet. A bottle or bridge root that is `None` is not provisioned and holds no copy.
//! One bridge root is the `steamapps` of one title's per-game bridge bottle, resolved by the caller
//! (`pollRootsFor`, `libraryShims`) while the TS owns the bottle config. No bridge bottle is shared
//! between titles.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use gamelib_core::shutdown::Shutdown;
use gamelib_steampoll::acf_copies::scan_downloading_app_ids;
use gamelib_steampoll::acf_state::{
    read_acf_state, steam_libraries, AcfSource as PollSource, AcfState, PollRoots,
};
use gamelib_steampoll::constants::STATE_FLAG_FULLY_INSTALLED;
use gamelib_steampoll::effects::copy_source_label;
use gamelib_steampoll::host::{Notification, NotifyText};
use gamelib_steampoll::uninstall::source_name;
use gamelib_store::json::Json;
use serde_json::{json, Map, Value};
use tokio::time::{sleep_until, Duration, Instant};
use tokio_util::sync::CancellationToken;

use crate::groups::{
    install_object, install_version_field, write_cleared, write_cleared_resumable, write_installed,
    AcfSource, InstallFields, ResumeOp,
};
use crate::owner::{Effect, HostPlatform, OpReply, Owner};
use crate::persist::PersistClass;

/// The longest a reconcile runs. Checked between roots and against each blocking read.
pub const RECONCILE_BOUND_MS: u64 = 10_000;

/// The name the running reconcile holds at the shutdown registry.
const REGISTRANT_NAME: &str = "steamlib-reconcile";

/// The toast of an interrupted install that boot found (`gamelib:steam.resumeAvailable.notify`).
const RESUME_NOTIFY_KEY: &str = "gamelib:steam.resumeAvailable.notify";

/// Steam EAppState bit 0x800: actively uninstalling.
const STATE_UNINSTALLING: u32 = 2048;

/// What a reconcile pass is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReconcileMode {
    /// The renderer is ready: the resume surface, then the diff.
    Boot,
    /// The window gained focus: the diff.
    Focus,
    /// A Refresh inserted these appIds: the diff over them.
    AfterRefresh { app_ids: Vec<String> },
    /// The signed-out boot: push every entry, then the diff.
    RestoreLocal,
}

/// One reconcile call.
#[derive(Debug, Clone)]
pub struct ReconcileInput {
    pub roots: PollRoots,
    pub mode: ReconcileMode,
    /// AppIds a live in-process install owns: the resume surface skips them (T-23-14).
    pub in_flight: Vec<String>,
    /// The appIds on the bridge allowlist. The allowlist is the TS's; the metadata half of the
    /// bridge-authoritative rule is read here, from `steam_metadata`.
    pub bridge_allowlist: Vec<String>,
    /// Diff only these appIds (every mode but `AfterRefresh`, which carries its own list). The caller names the
    /// titles whose bridge root `roots` holds: one bridge root is one bottle, and a per-game bridge bottle's titles
    /// must not be decided against another's (89-17). `None` diffs the whole library.
    pub only: Option<Vec<String>>,
}

impl ReconcileInput {
    pub fn new(roots: PollRoots, mode: ReconcileMode) -> ReconcileInput {
        ReconcileInput {
            roots,
            mode,
            in_flight: Vec::new(),
            bridge_allowlist: Vec::new(),
            only: None,
        }
    }
}

/// What a reconcile did.
#[derive(Debug, Clone, PartialEq)]
pub struct ReconcileReply {
    /// The owner's `rev` after the pass.
    pub rev: u64,
    /// The entries the diff changed, as held now, in library order.
    pub upserts: Vec<Json>,
    /// The appIds the boot resume surface announced, in the order it announced them.
    pub surfaced: Vec<String>,
    /// The appIds whose native install the diff just found on a Mac: the caller runs the arch check
    /// for the ones with no live install poll (`verifyMacArchGroundTruth`).
    pub flipped_native: Vec<String>,
    /// Every step ran: false when the bound or the shutdown token stopped it first.
    pub complete: bool,
    /// A manifest read failed, so no entry was touched (WR-01).
    pub skipped: bool,
    /// The titles this pass looked at whose manifest carries Steam's uninstalling flag, in library order, each as its
    /// decimal key and never as the stored `app_name`, so it is safe to log. A report only: it changes no verdict and
    /// no write. Whether Steam writes that bit to disk is not proven, so an empty list says nothing about a removal.
    pub uninstalling: Vec<String>,
}

/// One fully installed manifest, as the installed maps hold it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledAcf {
    pub install_path: String,
    pub size_on_disk: String,
    pub buildid: Option<String>,
}

/// AppId (decimal) to its fully installed manifest, for one source's roots.
pub type InstalledMap = HashMap<String, InstalledAcf>;

/// One manifest pass over a source's roots.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceRead {
    /// The manifests whose StateFlags has bit 4.
    pub installed: InstalledMap,
    /// The decimal appIds whose manifest has StateFlags without bit 4: the test `scan_downloading_app_ids`
    /// applies, so a record with no StateFlags is in neither set.
    pub incomplete: HashSet<String>,
    /// The decimal appIds whose manifest has the uninstalling flag, whether or not it has bit 4.
    pub uninstalling: HashSet<String>,
}

/// What a reconcile reads from disk. The default reads through `gamelib-steamfiles` and
/// `gamelib-steampoll` (no reader of its own); tests inject a scripted one.
pub trait ReconcileFs: Send + Sync + 'static {
    /// `buildInstalledMap`, `buildBottleInstalledMap` or `buildBridgeInstalledMap`: the manifests of
    /// `source`'s roots whose StateFlags has bit 4. `Err` when the library list could not be read: a
    /// failed read says nothing about what is installed.
    fn installed(&self, roots: &PollRoots, source: AcfSource) -> Result<InstalledMap, String>;
    /// [`ReconcileFs::installed`] together with the appIds whose manifest is there but not fully installed,
    /// from the same pass. The default knows only the installed map, so its `incomplete` is empty.
    fn read_source(&self, roots: &PollRoots, source: AcfSource) -> Result<SourceRead, String> {
        self.installed(roots, source).map(|installed| SourceRead {
            installed,
            incomplete: HashSet::new(),
            uninstalling: HashSet::new(),
        })
    }
    /// The appIds with a manifest that is not fully installed, across the native libraries
    /// (`scanDownloadingAppIds` before its library filter). `None` when the scan was not answered (the
    /// library list could not be read): that says nothing about the disk, so the caller clears nothing
    /// on the strength of it.
    fn downloading(&self, roots: &PollRoots) -> Option<Vec<String>>;
    /// `breadcrumbAppIsFullyInstalledOnDisk`: the manifest in `steamapps_dir` is fully installed.
    fn breadcrumb_installed(&self, steamapps_dir: &str, app_id: &str) -> bool;
    /// `readAcfState` for one appId on one source.
    fn read_state(&self, roots: &PollRoots, app_id: &str, source: AcfSource) -> AcfState;
}

/// The real reader.
pub struct SteampollFs;

fn poll_source(source: AcfSource) -> PollSource {
    match source {
        AcfSource::Native => PollSource::Native,
        AcfSource::Bottle => PollSource::Bottle,
        AcfSource::Bridge => PollSource::Bridge,
    }
}

/// JS `parseInt(s, 10)` for a non-negative integer: the leading digits, else `None`.
fn parse_int_prefix(s: &str) -> Option<u64> {
    let digits: String = s
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

impl ReconcileFs for SteampollFs {
    fn installed(&self, roots: &PollRoots, source: AcfSource) -> Result<InstalledMap, String> {
        self.read_source(roots, source).map(|r| r.installed)
    }

    fn read_source(&self, roots: &PollRoots, source: AcfSource) -> Result<SourceRead, String> {
        let dirs: Vec<String> = match source {
            AcfSource::Native => steam_libraries(&roots.steam_root, true)?
                .iter()
                .map(|l| l.join("steamapps").to_string_lossy().into_owned())
                .collect(),
            AcfSource::Bottle => match &roots.bottle_steamapps_root {
                Some(root) => vec![root.clone()],
                None => return Ok(SourceRead::default()),
            },
            AcfSource::Bridge => match &roots.bridge_steamapps_root {
                Some(root) => vec![root.clone()],
                None => return Ok(SourceRead::default()),
            },
        };
        let scan = gamelib_steamfiles::library::scan_acfs(&dirs);
        let mut read = SourceRead::default();
        for rec in scan.records {
            let Some(id) = rec.record.appid.as_deref().and_then(parse_int_prefix) else {
                continue;
            };
            let Some(flags) = rec.record.state_flags else {
                continue;
            };
            if flags & STATE_UNINSTALLING != 0 {
                read.uninstalling.insert(id.to_string());
            }
            if flags & STATE_FLAG_FULLY_INSTALLED == 0 {
                read.incomplete.insert(id.to_string());
                continue;
            }
            // The same path the polls build, so a poll's install and this diff agree on the string.
            let install_path = Path::new(&rec.steamapps_dir)
                .join("common")
                .join(rec.record.installdir.as_deref().unwrap_or(""))
                .to_string_lossy()
                .into_owned();
            // A later library wins, as `Map.set` does.
            read.installed.insert(
                id.to_string(),
                InstalledAcf {
                    install_path,
                    size_on_disk: rec.record.size_on_disk.unwrap_or_else(|| "0".to_string()),
                    buildid: rec.record.buildid,
                },
            );
        }
        Ok(read)
    }

    fn downloading(&self, roots: &PollRoots) -> Option<Vec<String>> {
        // The same strict read the install maps use: a list that cannot be read is not "nothing downloads".
        steam_libraries(&roots.steam_root, true).ok()?;
        Some(scan_downloading_app_ids(roots))
    }

    fn breadcrumb_installed(&self, steamapps_dir: &str, app_id: &str) -> bool {
        if steamapps_dir.is_empty()
            || app_id.is_empty()
            || !app_id.bytes().all(|b| b.is_ascii_digit())
        {
            return false;
        }
        let path = Path::new(steamapps_dir).join(format!("appmanifest_{app_id}.acf"));
        let res = gamelib_steamfiles::acf::read_acf(&path);
        if !res.exists || !res.parsed || res.read_error.is_some() {
            return false;
        }
        res.record
            .and_then(|r| r.state_flags)
            .is_some_and(|f| f & STATE_FLAG_FULLY_INSTALLED != 0)
    }

    fn read_state(&self, roots: &PollRoots, app_id: &str, source: AcfSource) -> AcfState {
        read_acf_state(roots, app_id, poll_source(source))
    }
}

/// Awaits one blocking read against the deadline and the shutdown token. `None` means the read was
/// abandoned (it keeps running on its own thread and holds nothing the owner waits for).
async fn run_bounded<T: Send + 'static>(
    deadline: Instant,
    token: &CancellationToken,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    if token.is_cancelled() || Instant::now() >= deadline {
        return None;
    }
    let read = tokio::task::spawn_blocking(work);
    tokio::select! {
        done = read => done.ok(),
        _ = sleep_until(deadline) => None,
        _ = token.cancelled() => None,
    }
}

/// The maps a pass read, in precedence order. `None` is a root that was not read.
struct Maps {
    native: Option<InstalledMap>,
    bottle: Option<InstalledMap>,
    bridge: Option<InstalledMap>,
    /// The appIds with a native manifest that is not fully installed: the evidence the boot surface sets the
    /// resume marker from. Empty unless the native root was read.
    native_incomplete: HashSet<String>,
    /// The appIds flagged as uninstalling in any root that was read.
    uninstalling: HashSet<String>,
}

impl Maps {
    fn of(&self, source: AcfSource) -> &Option<InstalledMap> {
        match source {
            AcfSource::Native => &self.native,
            AcfSource::Bottle => &self.bottle,
            AcfSource::Bridge => &self.bridge,
        }
    }
}

/// What the roots say about one entry.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Verdict {
    Installed(AcfSource, InstalledAcf),
    NotInstalled,
    /// The answer would come from a root that was not read.
    Undecided,
}

/// `refreshInstallState`'s selection: a bridge-authoritative title consults the bridge map alone;
/// any other takes native, else the bottle, else a bridge copy. Walking the sources in precedence order
/// and stopping at the first one that was not read is that selection over the roots that were.
fn decide(key: Option<&str>, bridge_authoritative: bool, maps: &Maps) -> Verdict {
    let order: &[AcfSource] = if bridge_authoritative {
        &[AcfSource::Bridge]
    } else {
        &[AcfSource::Native, AcfSource::Bottle, AcfSource::Bridge]
    };
    for source in order {
        let Some(map) = maps.of(*source) else {
            return Verdict::Undecided;
        };
        if let Some(found) = key.and_then(|k| map.get(k)) {
            return Verdict::Installed(*source, found.clone());
        }
    }
    Verdict::NotInstalled
}

fn install_fields(source: AcfSource, found: &InstalledAcf) -> InstallFields {
    InstallFields {
        install_path: found.install_path.clone(),
        size_on_disk: found.size_on_disk.clone(),
        buildid: found.buildid.clone(),
        source,
    }
}

/// Whether the entry's `install` holds `key` as exactly this string.
fn install_str_is(entry: &gamelib_store::json::Obj, key: &str, want: Option<&str>) -> bool {
    let have = match entry.get("install") {
        Some(Json::Obj(install)) => match install.get(key) {
            Some(Json::Str(s)) => Some(s.as_str()),
            _ => None,
        },
        _ => None,
    };
    have == want
}

fn title_of(entry: &Json) -> String {
    entry
        .get("title")
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_string()
}

fn status_effect(app_id: &str, status: &str) -> Effect {
    Effect::Emit {
        channel: "gameStatusUpdate",
        args: vec![json!({"appName": app_id, "runner": "steam", "status": status})],
    }
}

fn notice(title: &str, key: &str, default: &str, params: Map<String, Value>) -> Notification {
    Notification {
        title: NotifyText::Literal(title.to_string()),
        body: NotifyText::Key {
            key: key.to_string(),
            default: default.to_string(),
            params,
        },
    }
}

/// A candidate root of the survivor probe. A root that is not provisioned cannot hold a copy: absent,
/// not unknown (the TS guards each probe and logs).
fn candidate_state(
    fs: &dyn ReconcileFs,
    roots: &PollRoots,
    app_id: &str,
    source: AcfSource,
) -> AcfState {
    let unprovisioned = match source {
        AcfSource::Native => false,
        AcfSource::Bottle => roots.bottle_steamapps_root.is_none(),
        AcfSource::Bridge => roots.bridge_steamapps_root.is_none(),
    };
    if unprovisioned {
        return AcfState::Absent;
    }
    fs.read_state(roots, app_id, source)
}

impl Owner {
    /// `isBridgeAuthoritativeForInstallState`: on a Mac, an allowlisted title whose metadata says it
    /// runs only through the bridge (`mac_arch` is `32`, or the platforms were captured and it is not
    /// Mac native). The allowlist is the caller's; the metadata is `steam_metadata`.
    pub fn is_bridge_authoritative(&self, app_id: &str, allowlisted: bool) -> bool {
        if !allowlisted || self.host_platform() != HostPlatform::Mac {
            return false;
        }
        let Some(meta) = self.metadata_entry(app_id) else {
            return false;
        };
        if meta.get("mac_arch") == Some(&Json::Str("32".to_string())) {
            return true;
        }
        meta.get("platformsCaptured") == Some(&Json::Bool(true))
            && meta.get("is_mac_native") == Some(&Json::Bool(false))
    }

    /// [`Owner::reconcile_with`] over the real manifests.
    pub async fn reconcile(&self, input: ReconcileInput) -> ReconcileReply {
        self.reconcile_with(Arc::new(SteampollFs), input).await
    }

    /// One reconcile pass over `fs`, bounded by [`RECONCILE_BOUND_MS`] and the shutdown token.
    pub async fn reconcile_with(
        &self,
        fs: Arc<dyn ReconcileFs>,
        input: ReconcileInput,
    ) -> ReconcileReply {
        let shutdown: &Shutdown = &self.inner.shutdown;
        // Held for the pass and no longer: the abandoned read of a stalled root holds nothing.
        let _running = shutdown.register(REGISTRANT_NAME);
        let token = shutdown.token();
        let deadline = Instant::now() + Duration::from_millis(RECONCILE_BOUND_MS);

        let mut reply = ReconcileReply {
            rev: self.rev(),
            upserts: Vec::new(),
            surfaced: Vec::new(),
            flipped_native: Vec::new(),
            complete: true,
            skipped: false,
            uninstalling: Vec::new(),
        };

        if input.mode == ReconcileMode::Boot {
            let (surfaced, complete) = self
                .resume_surface(&fs, &input.roots, &input.in_flight, deadline, &token)
                .await;
            reply.surfaced = surfaced;
            reply.complete = complete;
        }
        if input.mode == ReconcileMode::RestoreLocal {
            let entries = self.snapshot().games;
            for entry in entries {
                self.emit("pushGameToLibrary", vec![entry.to_value()]);
            }
        }

        // The entries to diff, and nothing to read when there are none.
        let wanted: Option<HashSet<&str>> = match (&input.mode, &input.only) {
            (ReconcileMode::AfterRefresh { app_ids }, _) => {
                Some(app_ids.iter().map(String::as_str).collect())
            }
            (_, Some(only)) => Some(only.iter().map(String::as_str).collect()),
            _ => None,
        };
        let entries = self.snapshot().games;
        let targets: Vec<(String, Json)> = entries
            .into_iter()
            .filter_map(|e| {
                let id = e.get("app_name").and_then(Json::as_str)?.to_string();
                match &wanted {
                    Some(set) if !set.contains(id.as_str()) => None,
                    _ => Some((id, e)),
                }
            })
            .collect();
        if targets.is_empty() {
            reply.rev = self.rev();
            return reply;
        }

        let Some(maps) = self
            .read_maps(&fs, &input.roots, deadline, &token, &mut reply)
            .await
        else {
            reply.rev = self.rev();
            return reply;
        };

        let allow: HashSet<&str> = input.bridge_allowlist.iter().map(String::as_str).collect();
        for (app_id, listed) in targets {
            let bridge_authoritative =
                self.is_bridge_authoritative(&app_id, allow.contains(app_id.as_str()));
            let key = parse_int_prefix(&app_id).map(|n| n.to_string());
            if let Some(flagged) = key.as_ref().filter(|k| maps.uninstalling.contains(*k)) {
                reply.uninstalling.push(flagged.clone());
            }
            let verdict = decide(key.as_deref(), bridge_authoritative, &maps);
            let host = self.host_platform();
            let mut flipped_to_installed = false;
            let mut native_source = false;
            let mut changed = false;
            let after =
                self.edit_existing_when(&app_id, PersistClass::Coalesced, Vec::new(), |entry| {
                    // Written since this pass listed it: the reading may be older than that write.
                    if ["is_installed", "install"]
                        .into_iter()
                        .any(|member| entry.get(member) != listed.get(member))
                    {
                        return false;
                    }
                    match &verdict {
                        Verdict::Undecided => false,
                        Verdict::NotInstalled => {
                            // Only a flip changes anything: a version or a path is stale only for an install.
                            if entry.get("is_installed") == Some(&Json::Bool(false)) {
                                return false;
                            }
                            // A native manifest that is not fully installed keeps the resume marker.
                            if key
                                .as_deref()
                                .is_some_and(|k| maps.native_incomplete.contains(k))
                            {
                                write_cleared_resumable(entry);
                            } else {
                                write_cleared(entry);
                            }
                            changed = true;
                            true
                        }
                        Verdict::Installed(source, found) => {
                            let fields = install_fields(*source, found);
                            let flipped = entry.get("is_installed") != Some(&Json::Bool(true));
                            let version = install_version_field(found.buildid.as_deref());
                            let version_stale =
                                !install_str_is(entry, "version", version.as_deref());
                            let path_stale =
                                !install_str_is(entry, "install_path", Some(&found.install_path));
                            if !(flipped || version_stale || path_stale) {
                                return false;
                            }
                            flipped_to_installed = flipped;
                            native_source = *source == AcfSource::Native;
                            write_installed(entry, install_object(&fields, host));
                            changed = true;
                            true
                        }
                    }
                });
            if changed {
                if let Some(entry) = after.entry {
                    reply.upserts.push(entry);
                }
                if flipped_to_installed && native_source && host == HostPlatform::Mac {
                    reply.flipped_native.push(app_id);
                }
            }
        }
        reply.rev = self.rev();
        reply
    }

    /// Reads the three roots in precedence order, stopping at the first that stalls or is cut off. A root
    /// that is not provisioned is read as empty without a read. `None` when a read failed: the pass is
    /// skipped (`reply.skipped`).
    async fn read_maps(
        &self,
        fs: &Arc<dyn ReconcileFs>,
        roots: &PollRoots,
        deadline: Instant,
        token: &CancellationToken,
        reply: &mut ReconcileReply,
    ) -> Option<Maps> {
        let mut maps = Maps {
            native: None,
            bottle: roots
                .bottle_steamapps_root
                .is_none()
                .then(InstalledMap::new),
            bridge: roots
                .bridge_steamapps_root
                .is_none()
                .then(InstalledMap::new),
            native_incomplete: HashSet::new(),
            uninstalling: HashSet::new(),
        };
        for source in [AcfSource::Native, AcfSource::Bottle, AcfSource::Bridge] {
            if maps.of(source).is_some() {
                continue;
            }
            let (fs, roots) = (Arc::clone(fs), roots.clone());
            match run_bounded(deadline, token, move || fs.read_source(&roots, source)).await {
                Some(Ok(read)) => {
                    maps.uninstalling.extend(read.uninstalling);
                    match source {
                        AcfSource::Native => {
                            maps.native = Some(read.installed);
                            maps.native_incomplete = read.incomplete;
                        }
                        AcfSource::Bottle => maps.bottle = Some(read.installed),
                        AcfSource::Bridge => maps.bridge = Some(read.installed),
                    }
                }
                Some(Err(_)) => {
                    self.inner.host.log(&format!(
                        "install-state scan of the {} root failed; skipping this reconcile",
                        source_name(poll_source(source))
                    ));
                    reply.skipped = true;
                    return None;
                }
                None => {
                    self.inner.host.log(&format!(
                        "reconcile stopped before the {} root was read (bound or shutdown)",
                        source_name(poll_source(source))
                    ));
                    reply.complete = false;
                    break;
                }
            }
        }
        Some(maps)
    }

    /// The boot surface of `init()`: an install interrupted before the last exit is marked resumable
    /// and announced, never resumed. Returns the appIds announced and whether every step ran.
    ///
    /// A breadcrumb whose manifest turned out fully installed is cleared instead (260821-rb5 self-heal).
    /// An appId a live in-process install owns is skipped (T-23-14).
    ///
    /// When every step ran and the scan was answered, a marker that nothing backs (no manifest in the scan,
    /// no breadcrumb key, no live install) is then cleared, without a notification
    /// (`clear_unbacked_markers`): boot only ever sets a marker and a Refresh writes no resume
    /// key onto an entry it holds, so a persisted marker would otherwise outlive its install. A scan that
    /// was not answered (the library list unreadable, the bound or the shutdown token) clears nothing, and
    /// a marker cleared while a library drive is away is set again from its manifest at the next boot with
    /// the drive.
    pub async fn resume_surface(
        &self,
        fs: &Arc<dyn ReconcileFs>,
        roots: &PollRoots,
        in_flight: &[String],
        deadline: Instant,
        token: &CancellationToken,
    ) -> (Vec<String>, bool) {
        let mut complete = true;
        let breadcrumbs = self.breadcrumb_app_ids();
        let breadcrumb_set: HashSet<&str> = breadcrumbs.iter().map(String::as_str).collect();

        let scan_fs = Arc::clone(fs);
        let scan_roots = roots.clone();
        // `None` is a scan that did not run to an answer (the bound, the token, or an unreadable library
        // list). Nothing is surfaced from it, as before.
        let scan: Option<Vec<String>> =
            match run_bounded(deadline, token, move || scan_fs.downloading(&scan_roots)).await {
                Some(answer) => answer,
                None => {
                    complete = false;
                    None
                }
            };
        let downloading = scan.clone().unwrap_or_default();

        // The scan finds every downloading manifest; only a game the library holds can be surfaced.
        let mut seen = HashSet::new();
        let mut order: Vec<String> = Vec::new();
        for id in downloading.into_iter().chain(breadcrumbs.iter().cloned()) {
            if (breadcrumb_set.contains(id.as_str()) || self.get(&id).is_some())
                && seen.insert(id.clone())
            {
                order.push(id);
            }
        }

        let mut surfaced = Vec::new();
        for app_id in order {
            if token.is_cancelled() || Instant::now() >= deadline {
                complete = false;
                break;
            }
            if in_flight.contains(&app_id) {
                self.inner.host.log(&format!(
                    "skipping the resume surface for app {app_id}: a live install owns it"
                ));
                continue;
            }
            let existing = self.get(&app_id);
            if breadcrumb_set.contains(app_id.as_str()) {
                let dir = existing
                    .as_ref()
                    .and_then(|e| e.get("install"))
                    .and_then(|i| i.get("steamResumeTargetSteamappsDir"))
                    .and_then(Json::as_str)
                    .filter(|d| !d.is_empty())
                    .map(str::to_string);
                if let Some(dir) = dir {
                    let (check_fs, check_id) = (Arc::clone(fs), app_id.clone());
                    let on_disk = run_bounded(deadline, token, move || {
                        check_fs.breadcrumb_installed(&dir, &check_id)
                    })
                    .await;
                    // Fail toward surfacing: a read that did not finish says nothing.
                    if on_disk == Some(true) {
                        self.resume(&app_id, ResumeOp::Clear);
                        self.inner.host.log(&format!(
                            "app {app_id} carried an install-start breadcrumb but is fully installed: cleared it"
                        ));
                        continue;
                    }
                }
            }
            if existing.is_some() {
                self.resume(&app_id, ResumeOp::Surface);
            }
            self.inner.host.log(&format!(
                "app {app_id} has an interrupted install: surfacing it as resumable, not resuming"
            ));
            let title = existing.as_ref().map(title_of).unwrap_or_default();
            let mut params = Map::new();
            params.insert("game".to_string(), json!(title));
            self.notify(notice(
                &title,
                RESUME_NOTIFY_KEY,
                "An interrupted install for {{game}} is ready to resume — click Install to continue",
                params,
            ));
            surfaced.push(app_id);
        }
        if complete {
            if let Some(listed) = &scan {
                self.clear_unbacked_markers(listed, in_flight);
            }
        }
        (surfaced, complete)
    }

    /// The second half of the marker's life: a persisted marker with nothing behind it is cleared. The
    /// boot only ever sets a marker, so without this one outlives its install for ever: a Refresh writes
    /// no resume key onto an entry it holds, and a partial install the user removed in Steam would say
    /// "Resume Install" at every launch.
    ///
    /// A marker is backed by a manifest that is not fully installed (`listed`), by the breadcrumb keys on
    /// the entry, or by a live in-process install (`in_flight`); anything else is cleared, in memory and
    /// on the coalescing schedule, without a notification. The edit checks the entry's own keys again
    /// under the lock, because an install started since the selection has written its breadcrumb.
    ///
    /// Only called with an answered scan: a scan that could not be answered says nothing about the disk.
    /// A library drive that is not mounted reads as "no manifest", so its marker is cleared here and set
    /// again at the first boot with the drive.
    fn clear_unbacked_markers(&self, listed: &[String], in_flight: &[String]) {
        for app_id in self.unbacked_marker_app_ids() {
            if listed.contains(&app_id) || in_flight.contains(&app_id) {
                continue;
            }
            let before = self.rev();
            let reply = self.resume(&app_id, ResumeOp::ClearUnbacked);
            if reply.rev != before {
                self.inner.host.log(&format!(
                    "app {app_id} had a resume marker with nothing on disk behind it: cleared it"
                ));
            }
        }
    }

    /// `pollUninstallOnce` over the real manifests.
    pub fn uninstall_observe(
        &self,
        app_id: &str,
        source: AcfSource,
        roots: &PollRoots,
        bridge_authoritative: bool,
    ) -> OpReply {
        self.uninstall_observe_with(&SteampollFs, app_id, source, roots, bridge_authoritative)
    }

    /// One look at an uninstall in progress on `source`, as the TS `pollUninstallOnce` took it: the
    /// manifest is gone from `source` (so the badge flips, or a surviving copy on another root keeps
    /// it), or it is still being removed (a status), or the read learned nothing (nothing happens).
    ///
    /// A confirmed-absent bottle or bridge manifest also clears `forcedWindowsViaBottle` in
    /// `steam_metadata`, before the survivor probe, as a sub-key write that leaves the entry's other keys
    /// and their order alone. A survivor's size is read as `size_on_disk_bytes` reads it, so an empty or
    /// non-numeric SizeOnDisk is withheld (no `install_size`), as for the install poll (quick 261204-qz4).
    /// A surviving copy sends the copy-survives notice whether or not the owner holds an entry, and with no
    /// entry and no survivor only the status goes out. All three are quick 261203-qap, fixing the quirks
    /// Phase 89 copied (D-20). After the clear, the entry is pushed, either by the uninstall's own edit or,
    /// when the survivor probe defers, as held (quick 261204-nnf).
    pub fn uninstall_observe_with(
        &self,
        fs: &dyn ReconcileFs,
        app_id: &str,
        source: AcfSource,
        roots: &PollRoots,
        bridge_authoritative: bool,
    ) -> OpReply {
        match fs.read_state(roots, app_id, source) {
            // WR-01 of the 75 review: a failed read is never a confirmed absence.
            AcfState::Unknown => self.unchanged(app_id),
            AcfState::Absent => {
                self.uninstall_absent(fs, app_id, source, roots, bridge_authoritative)
            }
            AcfState::Downloading { .. } => {
                self.emit_status(app_id, "uninstalling");
                self.unchanged(app_id)
            }
            AcfState::Installed { state_flags, .. } => {
                if state_flags & STATE_UNINSTALLING != 0 {
                    self.emit_status(app_id, "uninstalling");
                }
                self.unchanged(app_id)
            }
        }
    }

    fn uninstall_absent(
        &self,
        fs: &dyn ReconcileFs,
        app_id: &str,
        source: AcfSource,
        roots: &PollRoots,
        bridge_authoritative: bool,
    ) -> OpReply {
        let cleared = matches!(source, AcfSource::Bottle | AcfSource::Bridge)
            && self.clear_forced_windows(app_id);
        let existing = self.get(app_id);

        // Every other root, in the fixed order, before declaring the title uninstalled. A
        // bridge-authoritative title counts a bridge copy only.
        let mut survivor: Option<(AcfSource, InstallFields)> = None;
        for candidate in [AcfSource::Native, AcfSource::Bottle, AcfSource::Bridge]
            .into_iter()
            .filter(|c| *c != source && (!bridge_authoritative || *c == AcfSource::Bridge))
        {
            match candidate_state(fs, roots, app_id, candidate) {
                AcfState::Unknown => {
                    self.inner.host.log(&format!(
                        "uninstall observation could not read the {} root for app {app_id}; deferring",
                        source_name(poll_source(candidate))
                    ));
                    // The uninstall edit that would push the entry is deferred to a later tick, so the clear's
                    // push goes out here; every other arm's edit pushes the entry itself (quick 261204-nnf).
                    if cleared {
                        self.push_held(app_id);
                    }
                    return self.unchanged(app_id);
                }
                AcfState::Installed {
                    install_path,
                    size_on_disk,
                    buildid,
                    ..
                } if !install_path.is_empty() => {
                    survivor = Some((
                        candidate,
                        InstallFields {
                            install_path,
                            size_on_disk,
                            buildid,
                            source: candidate,
                        },
                    ));
                    break;
                }
                _ => {}
            }
        }

        let title = existing.as_ref().map(title_of).unwrap_or_default();
        match (survivor, existing) {
            (Some((surv_source, fields)), _) => {
                // Quick 261203-qap, todos (a) and (c). A surviving copy is announced whether or not an entry is
                // held: with one, the install re-points at the copy and is pushed, then the status and the
                // notice go out; without one, nothing is written or fabricated and the status and the notice
                // (titled with nothing, the labels as with an entry) still go out. `install_object` reads the
                // size as `size_on_disk_bytes` does, so an empty or non-numeric SizeOnDisk is withheld (no
                // `install_size`, quick 261204-qz4).
                let mut params = Map::new();
                params.insert(
                    "removed".to_string(),
                    json!(copy_source_label(source_name(poll_source(source)))),
                );
                params.insert(
                    "survivor".to_string(),
                    json!(copy_source_label(source_name(poll_source(surv_source)))),
                );
                let note = notice(
                    &title,
                    "gamelib:steam.uninstall.copySurvives",
                    "Removed the {{removed}} copy. A {{survivor}} copy is still installed. To remove it too, uninstall the game again.",
                    params,
                );
                let host = self.host_platform();
                self.edit_existing(
                    app_id,
                    PersistClass::Coalesced,
                    vec![status_effect(app_id, "done"), Effect::Notify(note)],
                    |entry| write_installed(entry, install_object(&fields, host)),
                )
            }
            (None, None) => {
                // Quick 261203-qap, todo (b): every root confirmed absent and no entry. The status still goes
                // out through the same effect queue, so no spinner hangs, but no toast: there is no entry to
                // name. The edit applies to nothing, so nothing is written or fabricated; `write_cleared` keeps
                // the full-uninstall edit should a Refresh race an entry in between.
                self.edit_existing(
                    app_id,
                    PersistClass::Coalesced,
                    vec![status_effect(app_id, "done")],
                    write_cleared,
                )
            }
            _ => {
                // No survivor, or no entry to keep installed: the completion toast of a full uninstall.
                let note = notice(&title, "notify.uninstalled", "Game Uninstalled", Map::new());
                self.edit_existing(
                    app_id,
                    PersistClass::Coalesced,
                    vec![status_effect(app_id, "done"), Effect::Notify(note)],
                    write_cleared,
                )
            }
        }
    }

    /// `clearForcedWindowsViaBottle`: the flag goes to `false` when it is exactly `true`; an absent entry
    /// or any other value is left alone. Answers whether it wrote. The flag is not in the library entry, so
    /// nothing here pushes: a caller that wrote pushes the entry as held with `push_held` (quick 261204-nnf).
    pub(crate) fn clear_forced_windows(&self, app_id: &str) -> bool {
        let set = self
            .metadata_entry(app_id)
            .is_some_and(|m| m.get("forcedWindowsViaBottle") == Some(&Json::Bool(true)));
        if !set {
            return false;
        }
        match self.set_metadata_subkey(app_id, "forcedWindowsViaBottle", Json::Bool(false)) {
            Ok(wrote) => {
                self.inner.host.log(&format!(
                    "app {app_id}: cleared the forced Windows-via-bottle verdict (manifest confirmed absent)"
                ));
                wrote
            }
            Err(e) => {
                self.inner.host.log(&format!(
                    "app {app_id}: could not clear the forced Windows-via-bottle verdict ({:?})",
                    e.kind()
                ));
                false
            }
        }
    }

    /// Clears the forced Windows-via-bottle flag and pushes the entry, only when the flag was set. For a
    /// caller that removed the bottle or bridge install and has another one settle the entry, so that no
    /// bottle or bridge observation follows to clear it (quick 261230-l5r).
    pub fn forget_forced_windows(&self, app_id: &str) {
        if self.clear_forced_windows(app_id) {
            self.push_held(app_id);
        }
    }

    /// Re-pushes the entry as held when the owner holds one, and does nothing otherwise. Nothing in the entry
    /// changed, so `rev` and `steam_library` are untouched (quick 261204-nnf).
    pub(crate) fn push_held(&self, app_id: &str) {
        if let Some(entry) = self.get(app_id) {
            self.emit("pushGameToLibrary", vec![entry.to_value()]);
        }
    }

    fn emit_status(&self, app_id: &str, status: &str) {
        self.emit(
            "gameStatusUpdate",
            vec![json!({"appName": app_id, "runner": "steam", "status": status})],
        );
    }

    /// What an op that changed nothing reports: the current `rev` and the entry as held.
    fn unchanged(&self, app_id: &str) -> OpReply {
        OpReply {
            rev: self.rev(),
            entry: self.get(app_id),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acf(path: &str) -> InstalledAcf {
        InstalledAcf {
            install_path: path.to_string(),
            size_on_disk: "1".to_string(),
            buildid: None,
        }
    }

    fn maps(native: Option<&[&str]>, bottle: Option<&[&str]>, bridge: Option<&[&str]>) -> Maps {
        let build = |ids: Option<&[&str]>, root: &str| {
            ids.map(|ids| {
                ids.iter()
                    .map(|id| (id.to_string(), acf(&format!("/{root}/{id}"))))
                    .collect::<InstalledMap>()
            })
        };
        Maps {
            native: build(native, "native"),
            bottle: build(bottle, "bottle"),
            bridge: build(bridge, "bridge"),
            native_incomplete: HashSet::new(),
            uninstalling: HashSet::new(),
        }
    }

    #[test]
    fn native_outranks_bottle_and_bottle_outranks_bridge() {
        let m = maps(Some(&["1"]), Some(&["1", "2"]), Some(&["1", "2", "3"]));
        assert!(matches!(
            decide(Some("1"), false, &m),
            Verdict::Installed(AcfSource::Native, _)
        ));
        assert!(matches!(
            decide(Some("2"), false, &m),
            Verdict::Installed(AcfSource::Bottle, _)
        ));
        assert!(matches!(
            decide(Some("3"), false, &m),
            Verdict::Installed(AcfSource::Bridge, _)
        ));
        assert_eq!(decide(Some("4"), false, &m), Verdict::NotInstalled);
        assert_eq!(decide(None, false, &m), Verdict::NotInstalled);
    }

    #[test]
    fn a_bridge_authoritative_title_looks_at_the_bridge_alone() {
        let m = maps(Some(&["1"]), Some(&["1"]), Some(&["2"]));
        assert_eq!(decide(Some("1"), true, &m), Verdict::NotInstalled);
        assert!(matches!(
            decide(Some("2"), true, &m),
            Verdict::Installed(AcfSource::Bridge, _)
        ));
    }

    #[test]
    fn a_root_that_was_not_read_decides_only_what_an_earlier_root_already_did() {
        // Native read, the bottle stalled: a native copy still decides; "not in native" does not.
        let m = maps(Some(&["1"]), None, None);
        assert!(matches!(
            decide(Some("1"), false, &m),
            Verdict::Installed(AcfSource::Native, _)
        ));
        assert_eq!(decide(Some("2"), false, &m), Verdict::Undecided);
        // A bridge-authoritative title needs the bridge and nothing else.
        assert_eq!(decide(Some("1"), true, &m), Verdict::Undecided);
        let only_bridge = maps(None, None, Some(&["5"]));
        assert!(matches!(
            decide(Some("5"), true, &only_bridge),
            Verdict::Installed(AcfSource::Bridge, _)
        ));
        // Nothing read at all decides nothing.
        let none = maps(None, None, None);
        assert_eq!(decide(Some("1"), false, &none), Verdict::Undecided);
    }

    #[test]
    fn app_ids_read_like_parse_int() {
        assert_eq!(parse_int_prefix("1000"), Some(1000));
        assert_eq!(parse_int_prefix(" 12abc"), Some(12));
        assert_eq!(parse_int_prefix("abc"), None);
        assert_eq!(parse_int_prefix(""), None);
    }
}
