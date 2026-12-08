//! Redistributables (90.1-18, SC3, D-09): the Rust port of `depot/sharedRedist.ts`
//! (`downloadSharedRedistDepots`, the cache index and its read-modify-write), the three redist
//! helpers of `depotRust/install.ts` (`downloadSharedRedistDepotsRust`, `verifySharedRedistDepotRust`,
//! `sharedRedistInstallscriptsRust`), and the pure half of `bridge/sharedRedists.ts`
//! (`classifySharedRedist`, `declaredSharedRedistDepotIds`, `readInstallScript`).
//!
//! A game's appinfo declares shared depots with `depotfromapp: 228980` (Steamworks Common
//! Redistributables). [`download_shared_redist`] holds one lease for the whole call, reads the game's
//! and 228980's appinfo, and for each declared depot asks its key under 228980, reads the manifest's
//! installscript names (`depot_manifest_summary`), fetches the one installscript (a `select_files`
//! job), classifies it, and downloads the depot in full (an `install` job with no finalize, so no
//! ACF) into one shared cache. A depot the index already names at its current manifest is verified
//! (`verify_only`) instead of fetched. Every declared depot lands in exactly one of `depots`,
//! `failed` or `skipped`, as in the TS.
//!
//! The lock (95.1-04, SC1). A depot's section after its installscript names (the installscript read
//! or fetch, the verify or the full download, the index write) runs under the FIFO lock
//! `depot:<cache>|<id>`, and every index read-modify-write under `index:<cache>`
//! ([`crate::redist_locks`], the port of `sharedRedistLocks.ts`; the depot lock may take the index
//! lock, never the reverse). Two calls for one cache therefore serialise per depot in arrival order,
//! and the install-time and the Play-time run can no longer write the same files at once. The TS
//! bridge held one lock around the whole call; this is the finer shape the deleted
//! `depot/sharedRedist.ts` had. The manifest summary stays outside the lock, as in the recording.
//! A call queued on a depot lock waits for it; a cancel is seen as soon as it gets the lock.
//!
//! The index (the 90 WR-02 class, T-90.1-49). Every write reads the index fresh, mutates it, writes a
//! uniquely named temp file created exclusively (`create_new`) in the same directory, and renames it
//! over the index, so a crash never leaves torn JSON. An index that exists but cannot be read (an I/O
//! failure, not a parse failure) is never overwritten with an empty one: the write fails and the depot
//! is filed under `failed`. Corrupt JSON reads as `{}`, as in the TS, and is replaced.
//!
//! Nothing downloaded is trusted until its depot job verified it (T-90.1-51): a depot is reported ok
//! only after an `install` job completed (the crate SHA-1-checks every file) or, on the index fast
//! path, a `verify_only` job found nothing missing.
//!
//! Secret hygiene (T-28-04): a job and a depot ref carry keys, so nothing here logs one. Log lines name
//! app and depot ids, counts and statuses only.

use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use gamelib_depot::job::JobMode;
use gamelib_depot::outcome::Outcome;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::host::{CodeScope, InProcessJobHost};
use crate::install::ShutdownWatch;
use crate::job::{
    build_depot_job, job_host, log_outcome, random_job_id, run_depot_job, to_rust_depot_refs,
    to_rust_hosts, JobArgs,
};
use crate::location::{normalize_lexical, sanitize_installdir};
use crate::plan::{
    assert_numeric_app_id, fetch_app_info, fetch_depot_key, get_content_server_hosts,
    with_plan_build_retry, CancelToken, ContentServerHosts, DepotRefEntry, PlanError,
};
use crate::ports::{Acquired, InstallCtx};
use crate::progress::ProgressOpts;
use crate::redist_locks::{with_depot_lock, with_index_lock};
use crate::select::{js, AppinfoOrder};

/// The Steamworks Common Redistributables app that owns every shared redist depot.
pub const STEAM_COMMON_REDIST_APP_ID: &str = "228980";
/// The shared cache's index: depot id -> the manifest GID last downloaded complete.
pub const SHARED_REDIST_INDEX_FILE: &str = "gamelib-shared-redist-index.json";
/// The cache-root segment when 228980's `config.installdir` is absent, blank or rejected.
pub const SHARED_REDIST_DEFAULT_INSTALLDIR: &str = "Steamworks Shared";
/// The lease reason every redist call acquires with.
pub const SESSION_REASON: &str = "shared-redist";
/// The registrant a redist call holds while it runs (the Rust shutdown contract).
const SHUTDOWN_NAME: &str = "steam-shared-redist";
/// The branch a 228980 request code is asked on (`requestCodeRefresher`'s default).
const PUBLIC_BRANCH: &str = "public";
/// `HasRunKey`s of an auto kind live under this key, then `<family>\`.
const COMMON_REDIST_KEY_PREFIX: &str =
    "HKEY_LOCAL_MACHINE\\Software\\Valve\\Steam\\Apps\\CommonRedist\\";
/// How many temp names an index write tries before it gives up (each is created exclusively).
const TMP_NAME_ATTEMPTS: u32 = 16;

// ---------------------------------------------------------------------------------------------
// The installscript and the classifier (`bridge/sharedRedists.ts`)
// ---------------------------------------------------------------------------------------------

/// One `process N` / `command N` pair of an installscript entry.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallScriptProcess {
    pub process: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

/// An entry's `Requirement_OS`; each field absent when the script does not set it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequirementOs {
    #[serde(
        rename = "is64BitWindows",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub is64_bit_windows: Option<String>,
    #[serde(rename = "osType", default, skip_serializing_if = "Option::is_none")]
    pub os_type: Option<String>,
}

/// `InstallScriptEntry`: one named entry under `Run Process`, in the shape `readInstallScript`
/// answered (an absent `hasRunKey` or `command` left out, `requirementOs` null when absent).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallScriptEntry {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_run_key: Option<String>,
    #[serde(default)]
    pub minimum_has_run_value: i64,
    #[serde(default)]
    pub processes: Vec<InstallScriptProcess>,
    #[serde(default)]
    pub requirement_os: Option<RequirementOs>,
}

/// `SharedRedistKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SharedRedistKind {
    Vcredist,
    Directx,
    Other,
}

/// `SharedRedistClassification`: the kind and `<Family> <Version>` from the installscript path, or
/// `None` when the path does not have that shape.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Classification {
    pub kind: SharedRedistKind,
    pub label: Option<String>,
}

/// `hasCmdMetachar`: a character cmd.exe interprets on a `cmd /c` line (CR-01).
pub fn has_cmd_metachar(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            '&' | '|' | '<' | '>' | '^' | '(' | ')' | '%' | '!' | '@' | '"'
        )
    })
}

/// `hasDotDotSegment`: a `..` segment on either separator.
fn has_dot_dot_segment(p: &str) -> bool {
    p.split(['\\', '/']).any(|seg| seg == "..")
}

/// `SCRIPT_PATH_RE` (`/^_CommonRedist\\([^\\]+)\\([^\\]+)\\installscript\.vdf$/i`) over a path whose
/// `/` were turned into `\`: the family and version. The `i` flag folds ASCII only (non-unicode
/// regex canonicalisation never maps a non-ASCII character to an ASCII one).
fn script_path_parts(path: &str) -> Option<(&str, &str)> {
    let parts: Vec<&str> = path.split('\\').collect();
    match parts.as_slice() {
        [root, family, version, file]
            if root.eq_ignore_ascii_case("_CommonRedist")
                && !family.is_empty()
                && !version.is_empty()
                && file.eq_ignore_ascii_case("installscript.vdf") =>
        {
            Some((family, version))
        }
        _ => None,
    }
}

/// `s.slice(n)` where `n` counts UTF-16 code units, as a JS string index does.
fn slice_utf16(s: &str, n: usize) -> String {
    let units: Vec<u16> = s.encode_utf16().collect();
    String::from_utf16_lossy(units.get(n..).unwrap_or_default())
}

/// `classifySharedRedist`: a depot classified from its own installscript, never from a depot-id
/// table. `vcredist` / `directx` need the installscript path family, every HasRunKey under
/// `...\CommonRedist\<family>\` and every process under `%INSTALLDIR%\_CommonRedist\<family>\` (and,
/// for DirectX, ending `DXSETUP.exe`). Anything else, including a missing script, duplicate entry
/// names, a bare `msiexec` or a `..` segment, is `other`.
pub fn classify_shared_redist(
    script_path: &str,
    entries: Option<&[InstallScriptEntry]>,
) -> Classification {
    let path = script_path.replace('/', "\\");
    let parts = script_path_parts(&path);
    let label = parts.map(|(family, version)| format!("{family} {version}"));
    let other = |label: Option<String>| Classification {
        kind: SharedRedistKind::Other,
        label,
    };
    let (Some((family, _)), Some(entries)) = (parts, entries) else {
        return other(label);
    };
    if entries.is_empty() {
        return other(label);
    }

    let mut names: Vec<String> = Vec::with_capacity(entries.len());
    for e in entries {
        let n = e.name.to_lowercase();
        if names.contains(&n) {
            return other(label);
        }
        names.push(n);
    }

    let family = family.to_lowercase();
    let kind = match family.as_str() {
        "vcredist" => SharedRedistKind::Vcredist,
        "directx" => SharedRedistKind::Directx,
        _ => return other(label),
    };

    let key_prefix = format!("{COMMON_REDIST_KEY_PREFIX}{family}\\").to_lowercase();
    let proc_prefix = format!("%installdir%\\_commonredist\\{family}\\");
    let prefix_units = proc_prefix.encode_utf16().count();
    for e in entries {
        let key_ok = e
            .has_run_key
            .as_deref()
            .is_some_and(|k| !k.is_empty() && k.to_lowercase().starts_with(&key_prefix));
        if !key_ok || e.processes.is_empty() {
            return other(label);
        }
        for p in &e.processes {
            let lower = p.process.to_lowercase();
            if !lower.starts_with(&proc_prefix) || has_dot_dot_segment(&p.process) {
                return other(label);
            }
            // The `%INSTALLDIR%` prefix itself is the only `%` an auto kind may carry.
            if has_cmd_metachar(&slice_utf16(&p.process, prefix_units)) {
                return other(label);
            }
            let ext_ok = match kind {
                SharedRedistKind::Directx => lower.ends_with("dxsetup.exe"),
                _ => lower.ends_with(".exe") || lower.ends_with(".cmd"),
            };
            if !ext_ok {
                return other(label);
            }
        }
    }
    Classification { kind, label }
}

/// `declaredSharedRedistDepotIds`: the depot ids in a game's appinfo whose `depotfromapp` is exactly
/// 228980, in `Object.entries` order. Other shared apps (1007 carries steamclient DLLs) are never
/// included (T-rkj-05).
pub fn declared_shared_redist_depot_ids(appinfo: &Value) -> Vec<String> {
    let depots = js::prop(Some(appinfo), "depots");
    if !js::truthy(depots) || !depots.is_some_and(|d| d.is_object() || d.is_array()) {
        return Vec::new();
    }
    js::entries(depots)
        .into_iter()
        .filter(|(id, _)| js::is_digits(id))
        .filter(|(_, d)| d.is_object() || d.is_array())
        .filter(|(_, d)| {
            js::prop(Some(d), "depotfromapp").is_some_and(|from| {
                (from.is_string() || from.is_number())
                    && js::to_string(Some(from)) == STEAM_COMMON_REDIST_APP_ID
            })
        })
        .map(|(id, _)| id)
        .collect()
}

/// `readInstallScript`: the installscript entries of the file at `path` (`gamelib-steamfiles`), or
/// `None` for a missing or unparseable script, the same value a script with no `Run Process` block
/// gives.
pub fn read_installscript(path: &Path) -> Option<Vec<InstallScriptEntry>> {
    let read = gamelib_steamfiles::readers::read_installscript(path);
    Some(
        read.entries?
            .into_iter()
            .map(|e| InstallScriptEntry {
                name: e.name,
                has_run_key: e.has_run_key,
                minimum_has_run_value: e.minimum_has_run_value,
                processes: e
                    .processes
                    .into_iter()
                    .map(|p| InstallScriptProcess {
                        process: p.process,
                        command: p.command,
                    })
                    .collect(),
                requirement_os: e.requirement_os.map(|r| RequirementOs {
                    is64_bit_windows: r.is64_bit_windows,
                    os_type: r.os_type,
                }),
            })
            .collect(),
    )
}

// ---------------------------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------------------------

/// `resolveContainedPath`: `filename` (backslashes normalised) resolved under `root`, refused when it
/// escapes it (T-21-01). Pure path arithmetic: nothing is touched. Since quick 261204-7jd (merged in
/// 90.2-28) it compares the first segment, as its TS twin and `gamelib-depot` `post.rs` do: a file whose
/// own name begins with two dots is inside, a `..` segment is not.
pub fn resolve_contained_path(root: &Path, filename: &str) -> Result<PathBuf, String> {
    let dest = normalize_lexical(&root.join(filename.replace('\\', "/")));
    let refused = || {
        format!(
            "downloadDepotFiles: rejected path-traversal filename \"{filename}\" (escapes {})",
            root.display()
        )
    };
    let rel = dest.strip_prefix(root).map_err(|_| refused())?;
    if first_is_parent(rel) {
        return Err(refused());
    }
    Ok(dest)
}

/// The TS `rel.split(sep)[0] === '..'` (quick 261204-9n7 / 7jd): the first segment is exactly `..`.
fn first_is_parent(rel: &Path) -> bool {
    matches!(rel.components().next(), Some(Component::ParentDir))
}

/// `sharedRedistInstalldir` (WR-03): 228980's `config.installdir` as a cache-root segment, through
/// the same containment check a game installdir gets, and with no cmd metacharacter (every installer
/// path is built under it and a `.cmd` reaches `cmd /c`). Absent, blank or rejected falls back to
/// [`SHARED_REDIST_DEFAULT_INSTALLDIR`].
fn shared_redist_installdir(candidate: Option<&Value>, cache: &Path) -> String {
    let Some(text) = candidate.and_then(Value::as_str) else {
        return SHARED_REDIST_DEFAULT_INSTALLDIR.to_string();
    };
    if js::trim(text).is_empty() {
        return SHARED_REDIST_DEFAULT_INSTALLDIR.to_string();
    }
    let checked = sanitize_installdir(Some(text), STEAM_COMMON_REDIST_APP_ID, cache)
        .map_err(|e| e.to_string())
        .and_then(|safe| {
            if has_cmd_metachar(&safe) {
                Err("installdir contains a cmd metacharacter".to_string())
            } else {
                Ok(safe)
            }
        });
    match checked {
        Ok(safe) => safe,
        Err(why) => {
            log::warn!(
                "shared redists: rejected 228980 installdir {}, using \"{SHARED_REDIST_DEFAULT_INSTALLDIR}\": {why}",
                serde_json::to_string(text).unwrap_or_default()
            );
            SHARED_REDIST_DEFAULT_INSTALLDIR.to_string()
        }
    }
}

/// `publicManifestGid`: the public manifest of a 228980 depot entry, a plain string or `{ gid }`.
fn public_manifest_gid(entry: Option<&Value>) -> Option<String> {
    let public = js::prop(js::prop(entry, "manifests"), "public");
    if let Some(gid) = public.and_then(Value::as_str).filter(|g| !g.is_empty()) {
        return Some(gid.to_string());
    }
    let gid = js::prop(public, "gid").filter(|g| g.is_string() || g.is_number())?;
    Some(js::to_string(Some(gid))).filter(|g| !g.is_empty())
}

// ---------------------------------------------------------------------------------------------
// The cache index
// ---------------------------------------------------------------------------------------------

/// The index as depot id -> GID pairs in `Object.entries` order.
type Index = Vec<(String, String)>;

fn index_path(cache: &Path) -> PathBuf {
    cache.join(SHARED_REDIST_INDEX_FILE)
}

/// The index's text parsed as the TS did: anything not a JSON object is `{}`, and only string values
/// are kept.
fn parse_index(bytes: &[u8]) -> Index {
    let text = String::from_utf8_lossy(bytes);
    let Ok(raw) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    if !raw.is_object() {
        return Vec::new();
    }
    js::entries(Some(&raw))
        .into_iter()
        .filter_map(|(k, v)| Some((k, v.as_str()?.to_string())))
        .collect()
}

/// `readSharedRedistIndex`: the index, `{}` for any failure (the fast-path read).
pub fn read_index(cache: &Path) -> Index {
    fs::read(index_path(cache))
        .map(|bytes| parse_index(&bytes))
        .unwrap_or_default()
}

/// The read of a read-modify-write: a missing index is `{}` and a corrupt one is `{}` (it is
/// replaced, as in the TS), but one that exists and cannot be read is an error, so it is never
/// overwritten with an empty one (T-90.1-49).
fn read_index_for_update(cache: &Path) -> Result<Index, String> {
    match fs::read(index_path(cache)) {
        Ok(bytes) => Ok(parse_index(&bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!(
            "shared redist index unreadable ({:?}); not replacing it",
            e.kind()
        )),
    }
}

/// `JSON.stringify(index, null, 2)`: array-index keys in ascending numeric order, then the rest.
fn stringify_index(index: &Index) -> String {
    if index.is_empty() {
        return "{}".to_string();
    }
    let mut numeric: Vec<&(String, String)> = index
        .iter()
        .filter(|(k, _)| js::is_array_index(k))
        .collect();
    numeric.sort_by_key(|(k, _)| k.parse::<u64>().unwrap_or(0));
    let rest = index.iter().filter(|(k, _)| !js::is_array_index(k));
    let lines: Vec<String> = numeric
        .into_iter()
        .chain(rest)
        .map(|(k, v)| {
            format!(
                "  {}: {}",
                serde_json::to_string(k).unwrap_or_default(),
                serde_json::to_string(v).unwrap_or_default()
            )
        })
        .collect();
    format!("{{\n{}\n}}", lines.join(",\n"))
}

/// The temp-name sequence (`nextTmpSeq`): unique within the process; the pid makes it unique across
/// processes, and `create_new` makes a collision a retry, never a shared file.
fn next_tmp_seq() -> u64 {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    SEQ.fetch_add(1, Ordering::Relaxed) + 1
}

/// Writes `text` to `target` through a uniquely named temp file in the same directory, created
/// exclusively, flushed, then renamed over `target`. The temp file is removed on any failure.
fn write_atomically(target: &Path, text: &str) -> Result<(), String> {
    let mut attempt = 0;
    let (tmp, mut file) = loop {
        let mut name = target.as_os_str().to_owned();
        name.push(format!(".{}.{}.tmp", std::process::id(), next_tmp_seq()));
        let tmp = PathBuf::from(name);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && attempt < TMP_NAME_ATTEMPTS => {
                attempt += 1;
            }
            Err(e) => return Err(format!("shared redist index temp file: {:?}", e.kind())),
        }
    };
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all())
        .and_then(|()| {
            drop(file);
            fs::rename(&tmp, target)
        });
    written.map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("shared redist index write: {:?}", e.kind())
    })
}

/// `updateSharedRedistIndex`: a read-modify-write from a fresh read, written atomically.
/// Runs under the `index:<cache>` lock, so two calls' writes never interleave their read and write.
fn update_index(cache: &Path, mutate: impl FnOnce(&mut Index)) -> Result<(), String> {
    with_index_lock(cache, || {
        let mut index = read_index_for_update(cache)?;
        mutate(&mut index);
        fs::create_dir_all(cache)
            .map_err(|e| format!("shared redist cache dir: {:?}", e.kind()))?;
        write_atomically(&index_path(cache), &stringify_index(&index))
    })
    .map_err(|e| e.to_string())?
}

fn index_set(index: &mut Index, id: &str, gid: &str) {
    match index.iter_mut().find(|(k, _)| k == id) {
        Some(slot) => slot.1 = gid.to_string(),
        None => index.push((id.to_string(), gid.to_string())),
    }
}

fn index_delete(index: &mut Index, id: &str) {
    index.retain(|(k, _)| k != id);
}

// ---------------------------------------------------------------------------------------------
// The depot jobs (`depotRust/install.ts`)
// ---------------------------------------------------------------------------------------------

/// One shared redist depot as its jobs need it: the held lease, the depot (key included: never log
/// it), the 228980 content servers, the cache install root and the call's cancel token and id namer.
pub struct RedistJob<'a> {
    pub lease_id: u32,
    pub depot: &'a DepotRefEntry,
    pub hosts: &'a ContentServerHosts,
    /// `<cache>/common/<installdir>`, absolute.
    pub install_root: &'a str,
    pub cancel: &'a CancelToken,
    pub new_id: &'a dyn Fn() -> String,
}

/// `runSharedRedistJob`: one ordinary job with no finalize (so no ACF) under the shared cache root.
/// A `verify_only` job runs with a no-op event sink; the others feed a progress mapper for 228980.
fn run_shared_redist_job(
    ctx: &InstallCtx,
    job: &RedistJob,
    mode: JobMode,
    select_paths: Option<&[String]>,
) -> Result<Value, String> {
    let job_id = (job.new_id)();
    let request = build_depot_job(&JobArgs {
        job_id: &job_id,
        app_id: STEAM_COMMON_REDIST_APP_ID,
        mode,
        install_root: job.install_root,
        refs: std::slice::from_ref(job.depot),
        hosts: job.hosts,
        finalize: None,
        select_paths,
        old_gid_by_depot: None,
        retired_depots: &[],
    });
    let host = if mode == JobMode::VerifyOnly {
        InProcessJobHost::with_scope(
            job_id.clone(),
            job.lease_id,
            STEAM_COMMON_REDIST_APP_ID.to_string(),
            CodeScope::from_request(request.as_value(), PUBLIC_BRANCH),
            ctx.cm.clone(),
            Box::new(|_| {}),
        )
    } else {
        job_host(
            ctx,
            &request,
            job.lease_id,
            PUBLIC_BRANCH,
            ProgressOpts::default(),
        )
    };
    let outcome = run_depot_job(ctx, "depot_job_run", &request, host, job.cancel)?;
    if let Ok(o) = serde_json::from_value::<Outcome>(outcome.clone()) {
        log_outcome(&request, &o);
    }
    Ok(outcome)
}

/// `downloadSharedRedistDepotsRust`: the whole depot (`install`), or only `select_paths` (a
/// `select_files` job, the installscript). True only when the job completed.
pub fn download_shared_redist_depot(
    ctx: &InstallCtx,
    job: &RedistJob,
    select_paths: Option<&[String]>,
) -> Result<bool, String> {
    let mode = if select_paths.is_some() {
        JobMode::SelectFiles
    } else {
        JobMode::Install
    };
    let outcome = run_shared_redist_job(ctx, job, mode, select_paths)?;
    Ok(outcome.get("status").and_then(Value::as_str) == Some("completed"))
}

/// `verifySharedRedistDepotRust` (WR-05): a `verify_only` job, every file SHA-1-checked against the
/// manifest and nothing fetched. The normalised paths that are missing or differ, or `None` when the
/// job could not verify at all (the caller treats that as a damaged cache).
pub fn verify_shared_redist_depot(
    ctx: &InstallCtx,
    job: &RedistJob,
) -> Result<Option<Vec<String>>, String> {
    let outcome = run_shared_redist_job(ctx, job, JobMode::VerifyOnly, None)?;
    if outcome.get("status").and_then(Value::as_str) != Some("completed") {
        return Ok(None);
    }
    Ok(outcome
        .get("missing")
        .and_then(Value::as_array)
        .map(|m| m.iter().map(|p| js::to_string(Some(p))).collect::<Vec<_>>()))
}

/// `sharedRedistInstallscriptsRust`: the installscript filenames of one shared redist depot as the
/// manifest spells them, from a manifest summary (D-02). Fails when the summary fails or names no
/// summary for the depot, so the caller files the depot under `failed`.
pub fn read_installscripts(ctx: &InstallCtx, job: &RedistJob) -> Result<Vec<String>, String> {
    // The crate routes its token requests under the request's jobId (73-12).
    let job_id = format!("summary-{STEAM_COMMON_REDIST_APP_ID}-{}", (job.new_id)());
    let request = json!({
        "appId": STEAM_COMMON_REDIST_APP_ID,
        "depots": to_rust_depot_refs(std::slice::from_ref(job.depot), None),
        "hosts": to_rust_hosts(job.hosts),
        "patterns": [],
        "jobId": job_id,
    });
    let host = InProcessJobHost::with_scope(
        job_id,
        job.lease_id,
        STEAM_COMMON_REDIST_APP_ID.to_string(),
        CodeScope::from_request(&request, PUBLIC_BRANCH),
        ctx.cm.clone(),
        Box::new(|_| {}),
    );
    let res = ctx
        .jobs
        .run("depot_manifest_summary", &request, host.clone());
    host.finish();
    let res = res?;
    if let Some(error) = res.get("error") {
        return Err(format!(
            "shared redist depot {}: manifest summary failed ({})",
            job.depot.depot_id,
            js::to_string(error.get("kind"))
        ));
    }
    let summary = res
        .get("depots")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|d| d.get("depotId").and_then(Value::as_str) == Some(job.depot.depot_id.as_str()));
    let Some(summary) = summary else {
        let skipped: Vec<String> = res
            .get("skippedDepots")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|d| js::to_string(Some(d)))
            .collect();
        return Err(format!(
            "shared redist depot {}: no manifest summary (skipped: {})",
            job.depot.depot_id,
            if skipped.is_empty() {
                "none".to_string()
            } else {
                skipped.join(",")
            }
        ));
    };
    Ok(summary
        .get("installscripts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|s| js::to_string(Some(s)))
        .collect())
}

// ---------------------------------------------------------------------------------------------
// downloadSharedRedistDepots
// ---------------------------------------------------------------------------------------------

/// `DownloadSharedRedistOpts`, the part the op reads.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedistArgs {
    pub game_app_id: String,
    /// `<dir>/common/<installdir>/...` is written under this directory. Absolute.
    pub cache_steamapps_dir: PathBuf,
    /// Trusted-profile opt-ins; widen the policy for depots the game declares only.
    #[serde(default)]
    pub opt_in_depot_ids: Vec<String>,
    /// True only from the bridge install path, which may open the signed-in session. Play passes
    /// false: it can reuse a session that is already open but never opens one (Phase 54).
    #[serde(default)]
    pub allow_logon: bool,
}

/// `SharedRedistDepot`: one downloaded shared redist depot, ready for the bottle runner.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedRedistDepot {
    pub depot_id: String,
    pub gid: String,
    pub kind: SharedRedistKind,
    /// `<Family> <Version>` from the installscript path, else `depot <id>`.
    pub label: String,
    /// The host path of the install dir holding `_CommonRedist`.
    pub install_dir_host: String,
    pub entries: Vec<InstallScriptEntry>,
}

/// `SharedRedistDownloadResult`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SharedRedistResult {
    /// `offline`, `none`, `ok` or `aborted`. `aborted` (95.1-04) is a cancel that landed during the
    /// plan-build reads, before any depot was evaluated: the TS threw `DepotPlanAbortedError` there. It
    /// answers `depots` and `skipped` empty and `failed` the declared depots known at that point (none
    /// before the game's appinfo was read), so a caller never settles on it; the bridge runner maps it
    /// to `cancelled`.
    pub status: &'static str,
    /// Depots downloaded and classified runnable, in declared order.
    pub depots: Vec<SharedRedistDepot>,
    /// Declared ids that could not be evaluated or downloaded: retry next launch.
    pub failed: Vec<String>,
    /// Policy skips (kind `other` and not opted in) and an installscript path that escapes the cache
    /// root (hostile, not transient). A manifest-shaped problem a later Steam publish can fix (two
    /// installscripts, one that does not parse) is `failed` since 95.1-04, so the next launch retries.
    pub skipped: Vec<String>,
}

impl SharedRedistResult {
    /// An abort during the plan-build reads: every declared depot known so far is `failed`, so none
    /// is settled as done or as a permanent skip.
    fn aborted(declared: Vec<String>) -> SharedRedistResult {
        SharedRedistResult {
            failed: declared,
            ..SharedRedistResult::empty("aborted")
        }
    }

    fn empty(status: &'static str) -> SharedRedistResult {
        SharedRedistResult {
            status,
            depots: Vec::new(),
            failed: Vec::new(),
            skipped: Vec::new(),
        }
    }
}

/// Where one declared depot landed.
enum DepotLanding {
    Ok(Box<SharedRedistDepot>),
    Failed,
    Skipped,
}

/// [`download_shared_redist_with`] with a fresh cancel token, fresh job ids and no component callback.
pub fn download_shared_redist(ctx: &InstallCtx, args: &RedistArgs) -> Result<Value, PlanError> {
    download_shared_redist_with(ctx, args, &CancelToken::new(), &random_job_id, &|_| {})
}

/// `downloadSharedRedistDepots`: the 228980 depots the game declares, downloaded and each classified
/// from its own installscript. Answers the `SharedRedistDownloadResult` (`offline` when no lease could
/// be had, `aborted` when a cancel landed during the plan-build reads: 95.1-04, a documented delta, the
/// TS threw `DepotPlanAbortedError` there). An `Err` is what the TS still throws (a game or 228980
/// appinfo read that failed, an install root outside the cache): the caller does not settle its ledger.
///
/// `cancel` is the call's `AbortSignal`; a quit cancels it too. `new_id` names the jobs (production
/// passes [`random_job_id`]); `on_component` gets the component label before a depot's full download
/// starts. The lease is released on every exit.
pub fn download_shared_redist_with(
    ctx: &InstallCtx,
    args: &RedistArgs,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
    on_component: &dyn Fn(&str),
) -> Result<Value, PlanError> {
    let game = args.game_app_id.as_str();
    assert_numeric_app_id(game)?;

    // Dropped in reverse: the call ends, the watch stops, then the registrant goes.
    let _registrant = ctx.shutdown.register(SHUTDOWN_NAME);
    let quit = cancel.clone();
    let _watch = ShutdownWatch::start_with(ctx, "shared redist download", game, move || {
        quit.cancel();
    });

    let lease_id = if args.allow_logon {
        match ctx.cm.acquire(SESSION_REASON, Some(game)) {
            Acquired::Granted { lease_id, .. } => Some(lease_id),
            Acquired::Refused { .. } => None,
        }
    } else {
        ctx.cm.acquire_open(SESSION_REASON)
    };
    let Some(lease_id) = lease_id else {
        log::info!(
            "shared redists: Steam client offline, skipping for {game}{}",
            if args.allow_logon {
                ""
            } else {
                " (no open session and logon not allowed here)"
            }
        );
        return Ok(to_value(&SharedRedistResult::empty("offline")));
    };
    let held = crate::install::LeaseGuard::new(ctx.cm.clone(), lease_id);
    let out = download_leased(ctx, args, lease_id, cancel, new_id, on_component);
    drop(held);
    out.map(|result| to_value(&result))
}

fn to_value(result: &SharedRedistResult) -> Value {
    serde_json::to_value(result).unwrap_or(Value::Null)
}

/// `downloadSharedRedistDepotsLeased`.
fn download_leased(
    ctx: &InstallCtx,
    args: &RedistArgs,
    lease_id: u32,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
    on_component: &dyn Fn(&str),
) -> Result<SharedRedistResult, PlanError> {
    let game = args.game_app_id.as_str();
    let game_id: u32 = game
        .parse()
        .map_err(|_| PlanError::error(format!("shared redists: app id {game} is not a CM id")))?;
    let redist_id: u32 = STEAM_COMMON_REDIST_APP_ID.parse().unwrap_or(228_980);
    let mut order = AppinfoOrder::new();

    // An abort answers a result instead of throwing: nothing is declared yet, so nothing is `failed`.
    let game_info = match with_plan_build_retry(
        ctx,
        cancel,
        &format!("sharedRedist game appinfo {game}"),
        || fetch_app_info(ctx, lease_id, game_id, &mut order),
    ) {
        Ok(info) => info,
        Err(e) if e.is_aborted() => return Ok(SharedRedistResult::aborted(Vec::new())),
        Err(e) => return Err(e),
    };
    let declared = declared_shared_redist_depot_ids(&game_info);
    if declared.is_empty() {
        return Ok(SharedRedistResult::empty("none"));
    }

    // Every declared depot is known here, so an abort files them all under `failed`: none is settled.
    let redist_info =
        match with_plan_build_retry(ctx, cancel, "sharedRedist 228980 appinfo", || {
            fetch_app_info(ctx, lease_id, redist_id, &mut order)
        }) {
            Ok(info) => info,
            Err(e) if e.is_aborted() => return Ok(SharedRedistResult::aborted(declared)),
            Err(e) => return Err(e),
        };
    let cache = args.cache_steamapps_dir.as_path();
    if !cache.is_absolute() {
        return Err(PlanError::error(format!(
            "shared redist cache dir is not absolute: {}",
            cache.display()
        )));
    }
    let installdir = shared_redist_installdir(
        js::prop(js::prop(Some(&redist_info), "config"), "installdir"),
        cache,
    );
    let common_root = normalize_lexical(&cache.join("common"));
    let install_root = normalize_lexical(&common_root.join(&installdir));
    let contained = install_root
        .strip_prefix(&common_root)
        // The first segment, as `sharedRedist.ts` since quick 261204-9n7 (merged in 90.2-28).
        .is_ok_and(|rel| !rel.as_os_str().is_empty() && !first_is_parent(rel));
    if !contained {
        return Err(PlanError::error(format!(
            "shared redist install root escapes {}: {}",
            common_root.display(),
            install_root.display()
        )));
    }
    let install_root_text = install_root.to_string_lossy().into_owned();

    let mut hosts: Option<ContentServerHosts> = None;
    let mut out = SharedRedistResult::empty("ok");
    for id in &declared {
        let landing = (|| -> Result<DepotLanding, String> {
            let Some(gid) =
                public_manifest_gid(js::prop(js::prop(Some(&redist_info), "depots"), id))
            else {
                log::warn!("shared redists: 228980 appinfo has no public manifest for depot {id}");
                return Ok(DepotLanding::Failed);
            };
            let key =
                with_plan_build_retry(ctx, cancel, &format!("sharedRedist depot {id}"), || {
                    fetch_depot_key(ctx, lease_id, id, STEAM_COMMON_REDIST_APP_ID)
                })
                .map_err(|e| e.message)?;
            let depot = DepotRefEntry {
                depot_id: id.clone(),
                gid: gid.clone(),
                key_hex: key,
                owner_app_id: STEAM_COMMON_REDIST_APP_ID.to_string(),
                appinfo_rank: None,
            };
            // The content servers are asked once per call, on the first depot that gets this far
            // (`getHostInfo`); a failure files this depot and the next one asks again.
            if hosts.is_none() {
                hosts = Some(
                    get_content_server_hosts(ctx, lease_id, redist_id).map_err(|e| e.message)?,
                );
            }
            let Some(depot_hosts) = hosts.as_ref() else {
                return Ok(DepotLanding::Failed);
            };
            let job = RedistJob {
                lease_id,
                depot: &depot,
                hosts: depot_hosts,
                install_root: &install_root_text,
                cancel,
                new_id,
            };
            land_depot(ctx, args, &job, &install_root, on_component)
        })();
        match landing {
            Ok(DepotLanding::Ok(depot)) => out.depots.push(*depot),
            Ok(DepotLanding::Skipped) => out.skipped.push(id.clone()),
            Ok(DepotLanding::Failed) => out.failed.push(id.clone()),
            Err(why) => {
                log::warn!(
                    "shared redists: depot {id} could not be evaluated, will retry next launch: {why}"
                );
                out.failed.push(id.clone());
            }
        }
    }
    Ok(out)
}

/// One declared depot after its key: the installscript names, then (under the depot's FIFO lock, see
/// [`crate::redist_locks`]) the installscript (from the index or fetched alone), the classification
/// and policy, then the verify (index fast path) or the full download and the index write. The names
/// are read before the lock, as the TS read the manifest summary before it.
fn land_depot(
    ctx: &InstallCtx,
    args: &RedistArgs,
    job: &RedistJob,
    install_root: &Path,
    on_component: &dyn Fn(&str),
) -> Result<DepotLanding, String> {
    let id = job.depot.depot_id.as_str();
    let scripts = read_installscripts(ctx, job)?;
    let script_file = match scripts.as_slice() {
        [one] => one.clone(),
        _ => {
            // 95.1-04: a manifest Steam may still be publishing (the TS filed it as skipped for good).
            log::info!(
                "shared redists: depot {id} has {} installscript file(s) in its manifest, will retry next launch",
                scripts.len()
            );
            return Ok(DepotLanding::Failed);
        }
    };
    let script_path = match resolve_contained_path(install_root, &script_file) {
        Ok(path) => path,
        Err(why) => {
            // Stays `skipped` (95.1-04, A10 decided): a path that escapes the cache root is hostile,
            // not transient, and a retry would be handed the same manifest.
            log::warn!("shared redists: skipping depot {id}, unsafe installscript path: {why}");
            return Ok(DepotLanding::Skipped);
        }
    };

    with_depot_lock(args.cache_steamapps_dir.as_path(), id, || {
        land_depot_locked(
            ctx,
            args,
            job,
            install_root,
            &script_file,
            &script_path,
            on_component,
        )
    })
    .map_err(|e| e.to_string())?
}

/// [`land_depot`] from the cancel check on, with the depot's lock held.
fn land_depot_locked(
    ctx: &InstallCtx,
    args: &RedistArgs,
    job: &RedistJob,
    install_root: &Path,
    script_file: &str,
    script_path: &Path,
    on_component: &dyn Fn(&str),
) -> Result<DepotLanding, String> {
    let id = job.depot.depot_id.as_str();
    let gid = job.depot.gid.as_str();
    let cache = args.cache_steamapps_dir.as_path();

    if job.cancel.is_cancelled() {
        log::info!("shared redists: aborted before depot {id}");
        return Ok(DepotLanding::Failed);
    }

    // The installscript, from the GID index when present. A cached script that no longer parses
    // drops its index entry and is fetched again once before the depot is given up on.
    let indexed = read_index(cache)
        .into_iter()
        .find(|(k, _)| k == id)
        .map(|(_, v)| v);
    let mut from_index = indexed.as_deref() == Some(gid) && script_path.exists();
    let mut entries: Option<Vec<InstallScriptEntry>> = None;
    let mut script_failed = false;
    for _attempt in 0..2 {
        if !from_index {
            let select = [script_file.to_string()];
            if !download_shared_redist_depot(ctx, job, Some(&select))? {
                script_failed = true;
                break;
            }
        }
        entries = read_installscript(script_path);
        if entries.is_none() && from_index {
            log::warn!(
                "shared redists: cached installscript for depot {id} does not parse, re-downloading"
            );
            update_index(cache, |i| index_delete(i, id))?;
            from_index = false;
            continue;
        }
        break;
    }
    if script_failed {
        log::warn!("shared redists: installscript download failed for depot {id}");
        return Ok(DepotLanding::Failed);
    }
    let Some(entries) = entries else {
        // 95.1-04: a half-published manifest can serve a script that does not parse yet.
        log::info!(
            "shared redists: installscript of depot {id} did not parse, will retry next launch"
        );
        return Ok(DepotLanding::Failed);
    };

    let Classification { kind, label } = classify_shared_redist(script_file, Some(&entries));
    if kind == SharedRedistKind::Other && !args.opt_in_depot_ids.iter().any(|o| o == id) {
        log::info!(
            "shared redists: skipping depot {id} ({}), not VC++/DirectX and not opted in",
            label.as_deref().unwrap_or(script_file)
        );
        return Ok(DepotLanding::Skipped);
    }
    let display = label.unwrap_or_else(|| format!("depot {id}"));

    // The index only says the depot was complete once; verify the files are still there before the
    // runner relies on them, and repair the cache when they are not (WR-05).
    if from_index {
        let missing = verify_shared_redist_depot(ctx, job)?;
        let problem = match &missing {
            None => Some("verify did not complete".to_string()),
            Some(m) if !m.is_empty() => Some(format!(
                "{} file(s) missing or mismatched, first {}",
                m.len(),
                m[0]
            )),
            Some(_) => None,
        };
        if let Some(problem) = problem {
            log::warn!(
                "shared redists: cached depot {id} ({display}) is incomplete ({problem}), re-downloading"
            );
            update_index(cache, |i| index_delete(i, id))?;
            from_index = false;
        }
    }

    if !from_index {
        on_component(&display);
        if !download_shared_redist_depot(ctx, job, None)? {
            log::warn!("shared redists: download of depot {id} ({display}) did not complete");
            return Ok(DepotLanding::Failed);
        }
        update_index(cache, |i| index_set(i, id, gid))?;
    }

    Ok(DepotLanding::Ok(Box::new(SharedRedistDepot {
        depot_id: id.to_string(),
        gid: gid.to_string(),
        kind,
        label: display,
        install_dir_host: install_root.to_string_lossy().into_owned(),
        entries,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_index_is_written_as_json_stringify_with_two_spaces_in_numeric_key_order() {
        assert_eq!(stringify_index(&Vec::new()), "{}");
        let index = vec![
            ("229999".to_string(), "2".to_string()),
            ("228990".to_string(), "1".to_string()),
        ];
        assert_eq!(
            stringify_index(&index),
            "{\n  \"228990\": \"1\",\n  \"229999\": \"2\"\n}"
        );
    }

    #[test]
    fn an_index_write_goes_through_an_exclusive_temp_file_and_leaves_none_behind() {
        let dir = tempfile::tempdir().unwrap();
        update_index(dir.path(), |i| index_set(i, "228990", "9")).unwrap();
        update_index(dir.path(), |i| index_set(i, "228986", "8")).unwrap();
        let names: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec![SHARED_REDIST_INDEX_FILE.to_string()]);
        assert_eq!(
            read_index(dir.path()),
            vec![
                ("228986".to_string(), "8".to_string()),
                ("228990".to_string(), "9".to_string())
            ]
        );
    }

    #[test]
    fn corrupt_json_reads_as_empty_and_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(index_path(dir.path()), "{\"228990\": ").unwrap();
        assert!(read_index(dir.path()).is_empty());
        update_index(dir.path(), |i| index_set(i, "228990", "9")).unwrap();
        assert_eq!(
            read_index(dir.path()),
            vec![("228990".to_string(), "9".to_string())]
        );
    }

    #[test]
    fn an_unreadable_index_is_never_replaced() {
        // A directory where the index file should be: it exists and cannot be read as a file.
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(index_path(dir.path())).unwrap();
        fs::write(index_path(dir.path()).join("keep"), "x").unwrap();
        assert!(update_index(dir.path(), |i| index_set(i, "228990", "9")).is_err());
        assert!(index_path(dir.path()).join("keep").is_file());
        let leftovers: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[test]
    fn a_contained_path_resolves_and_an_escaping_one_is_refused() {
        let root = Path::new("/cache/common/Steamworks Shared");
        assert_eq!(
            resolve_contained_path(root, "_CommonRedist\\DirectX\\installscript.vdf").unwrap(),
            root.join("_CommonRedist/DirectX/installscript.vdf")
        );
        assert!(resolve_contained_path(root, "..\\..\\..\\evil\\installscript.vdf").is_err());
        assert!(resolve_contained_path(root, "/etc/passwd").is_err());
        // Quick 261204-7jd: a name that only begins with two dots is inside; a `..` segment is not.
        assert_eq!(
            resolve_contained_path(root, "..x\\a").unwrap(),
            root.join("..x/a")
        );
        assert!(resolve_contained_path(root, "..").is_err());
        assert!(resolve_contained_path(root, "a\\..\\..\\x").is_err());
    }

    #[test]
    fn a_rejected_installdir_falls_back() {
        let cache = Path::new("/cache");
        assert_eq!(
            shared_redist_installdir(Some(&json!("Shared & Co")), cache),
            SHARED_REDIST_DEFAULT_INSTALLDIR
        );
        assert_eq!(
            shared_redist_installdir(Some(&json!("..")), cache),
            SHARED_REDIST_DEFAULT_INSTALLDIR
        );
        assert_eq!(
            shared_redist_installdir(Some(&json!("  ")), cache),
            SHARED_REDIST_DEFAULT_INSTALLDIR
        );
        assert_eq!(
            shared_redist_installdir(Some(&json!("Common")), cache),
            "Common"
        );
    }
}
