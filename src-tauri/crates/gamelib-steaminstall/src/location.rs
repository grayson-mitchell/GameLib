//! The install target and installdir rules (90.1-09): the Rust port of `steam/installLocation.ts`,
//! `steam/acfInstalldir.ts` and `steam/acfInstalledDepots.ts`. Steam files are read through
//! `gamelib-steamfiles`.
//!
//! A native install lands in an existing, Steam-registered library's `steamapps` (D-08): Steam adopts
//! only an ACF it finds in a library `libraryfolders.vdf` lists. An override is honoured only when it
//! resolves to exactly one registered library; anything else falls back to the primary library
//! (T-21-17). Nothing here writes `libraryfolders.vdf`.
//!
//! The installdir comes from the target library's ACF when it names one (a reinstall lands where the
//! bytes already are), otherwise from PICS `config.installdir` (anonymous first, then a session that is
//! already open, never a new logon). Either way it passes [`sanitize_installdir`], the one sanitizer
//! (D-03, T-37-01, T-90.1-21): an absent or blank candidate is the `app_<id>` fallback, a denylisted or
//! escaping one is an [`UnsafeInstalldir`] error whose text is the TypeScript `UnsafeInstalldirError`
//! message. The default Steam root is the caller's `defaultSteamPath` setting, passed in; nothing here
//! reads the environment. Log lines name the app id only, never a path or an installdir (T-90.1-23).

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use gamelib_steamfiles::{acf, library};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ports::InstallCtx;
use crate::select::js;

/// The distro-packaged system Steam library. Added by [`steam_libraries`] on Linux only, only when the
/// directory exists, only after at least one `libraryfolders.vdf` library (D-01), and never twice.
pub const SYSTEM_STEAM_LIBRARY: &str = "/usr/share/steam";

/// `STEAM_PICS_TIMEOUT_MS`: the bound on one PICS read.
pub const PICS_TIMEOUT: Duration = Duration::from_millis(25_000);

/// The `acquireOpenAuthenticated` reason the installdir fallback passes.
pub const OPEN_SESSION_REASON: &str = "user-install";

const FALLBACK_INSTALLDIR_PREFIX: &str = "app_";

/// One registered Steam library (`SteamLibraryTarget`): `path` is the library root as
/// `libraryfolders.vdf` spells it, `steamapps_dir` the depot-download target under it. The TypeScript
/// reports no free bytes, so neither does this.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamLibraryTarget {
    pub path: String,
    pub steamapps_dir: PathBuf,
    pub is_primary: bool,
}

/// Where a depot download goes (`SteamInstallTarget`). `installdir_fallback_used` is true when the
/// chosen candidate was absent or blank and the install lands in `app_<id>` (D-04); it is omitted from
/// the wire when false.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallTarget {
    pub target_steamapps_dir: PathBuf,
    pub installdir: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub installdir_fallback_used: bool,
}

/// A rejected installdir (`UnsafeInstalldirError`): a security event, not a fallback. The message names
/// the untrusted candidate verbatim, never a resolved path, and always contains "traversal", which is
/// what the error classifier keys on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsafeInstalldir {
    pub message: String,
}

impl std::fmt::Display for UnsafeInstalldir {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for UnsafeInstalldir {}

/// Why [`resolve_steam_install_target`] has no target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocationError {
    /// No registered Steam library exists (a plain `Error` in the TypeScript).
    NoLibraries { app_id: String },
    /// The installdir candidate was rejected.
    Unsafe(UnsafeInstalldir),
}

impl LocationError {
    /// The TypeScript constructor name the error was thrown as.
    pub fn kind(&self) -> &'static str {
        match self {
            LocationError::NoLibraries { .. } => "Error",
            LocationError::Unsafe(_) => "UnsafeInstalldirError",
        }
    }
}

impl std::fmt::Display for LocationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LocationError::NoLibraries { app_id } => write!(
                f,
                "resolveSteamInstallTarget: no registered Steam libraries found for appId {app_id}"
            ),
            LocationError::Unsafe(unsafe_dir) => unsafe_dir.fmt(f),
        }
    }
}

impl std::error::Error for LocationError {}

impl From<UnsafeInstalldir> for LocationError {
    fn from(e: UnsafeInstalldir) -> Self {
        LocationError::Unsafe(e)
    }
}

/// `path.normalize`'s lexical rules over components: `.` dropped, `..` pops a preceding name (and is
/// dropped at a root), a trailing separator dropped. Touches no file.
pub fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out: Vec<Component> = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.last() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir) | Some(Component::Prefix(_)) => {}
                _ => out.push(component),
            },
            other => out.push(other),
        }
    }
    if out.is_empty() {
        return PathBuf::from(".");
    }
    out.iter().map(|c| c.as_os_str()).collect()
}

/// `path.resolve(p)`: absolute and normalised, a relative path taken from the working directory.
fn resolve_path(path: &str) -> PathBuf {
    let path = Path::new(path);
    if path.is_absolute() {
        normalize_lexical(path)
    } else {
        let cwd = std::env::current_dir().unwrap_or_default();
        normalize_lexical(&cwd.join(path))
    }
}

/// `join(a, b)`: joined and normalised.
fn join_normalized(base: &str, child: &str) -> PathBuf {
    normalize_lexical(&Path::new(base).join(child))
}

/// `getSteamLibraries` (D-01): every `libraryfolders.vdf` path whose directory exists, in the file's
/// order. A `libraryfolders.vdf` that is missing or does not parse is an empty list on every OS, so the
/// install target answers `NoLibraries` rather than a directory the user never chose. On Linux the
/// distro library [`SYSTEM_STEAM_LIBRARY`] follows the vdf's libraries when it exists (see
/// [`with_system_library`]). `default_steam_path` is the `defaultSteamPath` setting; its `'` characters
/// are dropped first, as the TypeScript does.
pub fn steam_libraries(default_steam_path: &str) -> Vec<String> {
    let root = default_steam_path.replace('\'', "");
    let vdf = Path::new(&root)
        .join("steamapps")
        .join("libraryfolders.vdf");
    let read = library::read_library_folders(&vdf);
    if !read.exists {
        log::debug!("Unable to load Steam Libraries, libraryfolders.vdf not found");
        return Vec::new();
    }
    if !read.parsed {
        return Vec::new();
    }
    let mut libraries = read.paths;
    libraries.retain(|path| Path::new(path).exists());
    let system = (cfg!(target_os = "linux") && Path::new(SYSTEM_STEAM_LIBRARY).exists())
        .then_some(SYSTEM_STEAM_LIBRARY);
    with_system_library(libraries, system)
}

/// Appends `system` to `libraries` (D-01): last, only when `libraries` is not empty (so it is never the
/// primary library by accident) and does not already hold it (compared after [`normalize_lexical`]; the
/// vdf's own order is kept). `None` adds nothing.
pub(crate) fn with_system_library(mut libraries: Vec<String>, system: Option<&str>) -> Vec<String> {
    let Some(system) = system else {
        return libraries;
    };
    let wanted = normalize_lexical(Path::new(system));
    let present = libraries
        .iter()
        .any(|path| normalize_lexical(Path::new(path)) == wanted);
    if !libraries.is_empty() && !present {
        libraries.push(system.to_string());
    }
    libraries
}

/// `listSteamLibraryTargets`: every registered library, primary (the first) first. Empty when no
/// `libraryfolders.vdf` library exists (D-01), so the primary is always a library the vdf names.
pub fn list_steam_library_targets(default_steam_path: &str) -> Vec<SteamLibraryTarget> {
    steam_libraries(default_steam_path)
        .into_iter()
        .enumerate()
        .map(|(index, path)| SteamLibraryTarget {
            steamapps_dir: join_normalized(&path, "steamapps"),
            path,
            is_primary: index == 0,
        })
        .collect()
}

/// `resolveOverride`: the library an override names, compared by resolved path (never by prefix), or
/// the primary library when the override is absent, blank or names no registered library. `None` only
/// when `libraries` is empty.
fn resolve_override<'a>(
    override_path: Option<&str>,
    libraries: &'a [SteamLibraryTarget],
) -> Option<&'a SteamLibraryTarget> {
    let primary = libraries
        .iter()
        .find(|lib| lib.is_primary)
        .or(libraries.first())?;
    let Some(override_path) = override_path.filter(|p| !js::trim(p).is_empty()) else {
        return Some(primary);
    };
    let resolved = resolve_path(override_path);
    match libraries
        .iter()
        .find(|lib| resolve_path(&lib.path) == resolved)
    {
        Some(found) => Some(found),
        None => {
            log::warn!("SteamGame: rejected an install-path override that is not a registered Steam library, defaulting to the primary library");
            Some(primary)
        }
    }
}

/// `resolveSteamLibraryRoot`: the registered library root an override maps to (D-08), or `None` when
/// no library is registered. Hands Steam's own InstallApp a folder it already knows.
pub fn resolve_steam_library_root(
    default_steam_path: &str,
    override_path: Option<&str>,
) -> Option<String> {
    let libraries = list_steam_library_targets(default_steam_path);
    resolve_override(override_path, &libraries).map(|lib| lib.path.clone())
}

/// `safeFallbackId`: every UTF-16 unit outside `[A-Za-z0-9_-]` becomes `_`; empty is `unknown`.
fn safe_fallback_id(app_id: &str) -> String {
    let mut out = String::new();
    for c in app_id.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            out.push(c);
        } else {
            out.extend(std::iter::repeat_n('_', c.len_utf16()));
        }
    }
    if out.is_empty() {
        "unknown".to_string()
    } else {
        out
    }
}

/// `fallbackInstalldirFor`: the `app_<id>` directory name, safe for any app id.
pub fn fallback_installdir_for(app_id: &str) -> String {
    format!("{FALLBACK_INSTALLDIR_PREFIX}{}", safe_fallback_id(app_id))
}

/// `INSTALLDIR_DENYLIST`: a separator, a leading or trailing dot, an ASCII control character, `:`, `"`
/// or a Windows reserved device name. A `..` inside a name (`a..b`) is allowed: `..` and `../x` still reject through the leading-dot
/// rule, `foo..` through the trailing-dot rule, and the containment check backs them all.
fn is_denylisted(candidate: &str) -> bool {
    candidate.contains(['/', '\\', ':', '"'])
        || candidate.starts_with('.')
        || candidate.ends_with('.')
        || candidate.chars().any(|c| c.is_ascii_control())
        || is_reserved_windows_stem(candidate)
}

/// A Windows reserved device name: the text before the first `.`, trailing spaces trimmed, is CON, PRN,
/// AUX, NUL, COM0 to COM9 or LPT0 to LPT9 in any case (`LPT1.txt` is as reserved as `LPT1`). Checked on
/// every platform, so a Windows-hostile name never reaches a library another machine may open. Only the
/// exact stem matches: `CONSOLE`, `COM10`, `Nullify` and `LPT` are ordinary names.
fn is_reserved_windows_stem(candidate: &str) -> bool {
    let stem = candidate
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ');
    let upper = stem.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            upper
                .strip_prefix(prefix)
                .is_some_and(|n| n.len() == 1 && n.bytes().all(|b| b.is_ascii_digit()))
        })
}

/// Where an installdir candidate was read from: PICS, or the target library's own ACF. Only the wording
/// of a rejection differs; both are as untrusted as each other (T-pym-01).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstalldirSource {
    Pics,
    Acf,
}

impl InstalldirSource {
    /// The start of a rejection message, up to the candidate.
    fn rejection_prefix(self) -> &'static str {
        match self {
            InstalldirSource::Pics => "SteamGame: rejected unsafe PICS installdir",
            InstalldirSource::Acf => "SteamGame: rejected unsafe ACF installdir",
        }
    }
}

/// `sanitizeInstalldir`: an absent or blank candidate is [`fallback_installdir_for`] (logged, never an
/// error); a denylisted candidate, or one that does not stay a single directory under
/// `<steamapps>/common`, is an [`UnsafeInstalldir`]; anything else passes unchanged. Pure path
/// arithmetic: no file is touched. `steamapps_dir` is where the candidate would land; the containment
/// rule needs no more of it than that the candidate is one plain name beneath it. The PICS-sourced
/// form of [`sanitize_installdir_from`].
pub fn sanitize_installdir(
    candidate: Option<&str>,
    app_id: &str,
    steamapps_dir: &Path,
) -> Result<String, UnsafeInstalldir> {
    sanitize_installdir_from(InstalldirSource::Pics, candidate, app_id, steamapps_dir)
}

/// [`sanitize_installdir`] naming where the candidate came from in a rejection message. The PICS text
/// is the recorded one byte for byte; the ACF text says `ACF`. Both keep "traversal".
pub fn sanitize_installdir_from(
    source: InstalldirSource,
    candidate: Option<&str>,
    app_id: &str,
    _steamapps_dir: &Path,
) -> Result<String, UnsafeInstalldir> {
    let prefix = source.rejection_prefix();
    let fallback = fallback_installdir_for(app_id);
    let Some(candidate) = candidate.filter(|c| !js::trim(c).is_empty()) else {
        log::warn!("SteamGame: PICS returned no usable installdir for appId {app_id} (absent or blank), using fallback \"{fallback}\"");
        return Ok(fallback);
    };
    if is_denylisted(candidate) {
        return Err(UnsafeInstalldir {
            message: format!(
                "{prefix} \"{candidate}\" for appId {app_id} (denylisted shape — traversal/separator/dot/control-char/colon/quote)"
            ),
        });
    }
    // Containment: resolved against the install root, the candidate must be exactly one plain child.
    let mut components = Path::new(candidate).components();
    let contained = matches!(
        (components.next(), components.next()),
        (Some(Component::Normal(name)), None) if name == std::ffi::OsStr::new(candidate)
    );
    if !contained {
        return Err(UnsafeInstalldir {
            message: format!(
                "{prefix} \"{candidate}\" for appId {app_id} (traversal — escapes the install root)"
            ),
        });
    }
    Ok(candidate.to_string())
}

/// `readAcfInstalldir`: the raw `AppState.installdir` of the app's ACF in `steamapps_dir`, `None` when
/// the ACF is missing, does not parse, or names a blank one. Unsanitised (D-03): every caller passes it
/// through [`sanitize_installdir`] before it is a write target.
pub fn read_acf_installdir(steamapps_dir: &Path, app_id: &str) -> Option<String> {
    acf::read_acf(&acf_path(steamapps_dir, app_id))
        .record?
        .installdir
        .filter(|dir| !js::trim(dir).is_empty())
}

/// What one PICS read said about the installdir (`InstalldirAnswer`).
struct InstalldirAnswer {
    installdir: Option<String>,
    public_only: bool,
}

/// `isPublicOnlyEntry`: the token-gated half was withheld (`missingToken`) or the entry is flagged
/// `public_only`.
pub fn is_public_only_entry(entry: Option<&Value>) -> bool {
    let Some(entry @ Value::Object(_)) = entry else {
        return false;
    };
    if js::prop(Some(entry), "missingToken") == Some(&Value::Bool(true)) {
        return true;
    }
    match js::prop(Some(entry), "appinfo") {
        Some(appinfo @ Value::Object(_)) => match js::prop(Some(appinfo), "public_only") {
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(n)) => n.as_f64() == Some(1.0),
            Some(Value::String(s)) => s == "1",
            _ => false,
        },
        _ => false,
    }
}

/// `queryInstalldir`: one bounded PICS read; a failure (a rejected read, a timeout, or a facade
/// `ok:false`) counts as public-only.
fn query_installdir(reply: Result<Value, String>, app_id: &str) -> InstalldirAnswer {
    let result = match reply {
        Ok(reply) if reply["ok"] == Value::Bool(true) => reply["result"].clone(),
        _ => {
            log::warn!("SteamGame: failed to read PICS installdir for appId {app_id}");
            return InstalldirAnswer {
                installdir: None,
                public_only: true,
            };
        }
    };
    let entry = js::prop(js::prop(Some(&result), "apps"), app_id);
    let installdir = js::prop(js::prop(js::prop(entry, "appinfo"), "config"), "installdir")
        .and_then(Value::as_str)
        .map(str::to_string);
    InstalldirAnswer {
        installdir,
        public_only: is_public_only_entry(entry),
    }
}

/// `fetchInstalldir`: PICS `config.installdir` over the anonymous client first; for a public-only
/// answer (a license-gated app) or a failed read, a session that is already open (never a new logon,
/// so Mac Steam's Friends session is never signed out); otherwise `None`. A non-numeric app id is
/// never looked up.
fn fetch_installdir(ctx: &InstallCtx, app_id: &str) -> Option<String> {
    if !js::is_digits(app_id) {
        log::warn!("SteamGame: rejected a non-numeric appId during install-location resolution");
        return None;
    }
    let Ok(numeric) = app_id.parse::<u32>() else {
        log::warn!("SteamGame: appId {app_id} is out of range during install-location resolution");
        return None;
    };
    let key = numeric.to_string();
    let anonymous = query_installdir(
        ctx.cm
            .anon_product_info(vec![numeric], Vec::new(), true, Some(PICS_TIMEOUT)),
        &key,
    );
    if anonymous.installdir.is_some() && !anonymous.public_only {
        return anonymous.installdir;
    }
    if let Some(lease) = ctx.cm.acquire_open(OPEN_SESSION_REASON) {
        let held = crate::install::LeaseGuard::new(ctx.cm.clone(), lease);
        let answer = query_installdir(
            ctx.cm
                .product_info(lease, vec![numeric], Vec::new(), true, Some(PICS_TIMEOUT)),
            &key,
        );
        drop(held);
        return answer.installdir;
    }
    log::info!("SteamGame: installdir for appId {app_id} unavailable anonymously (public_only) and no open Steam session, using the fallback name");
    None
}

/// `resolveSteamInstallTarget`: the steamapps directory and installdir a depot download targets. The
/// primary registered library unless `override_path` names another registered one (D-08, D-09); the
/// installdir from that library's ACF when it names one, else from PICS, sanitised either way (an
/// ACF is as untrusted as PICS, T-pym-01). `default_steam_path` is the `defaultSteamPath` setting.
pub fn resolve_steam_install_target(
    ctx: &InstallCtx,
    default_steam_path: &str,
    app_id: &str,
    override_path: Option<&str>,
) -> Result<InstallTarget, LocationError> {
    let libraries = list_steam_library_targets(default_steam_path);
    let Some(target) = resolve_override(override_path, &libraries) else {
        return Err(LocationError::NoLibraries {
            app_id: app_id.to_string(),
        });
    };
    let from_acf = read_acf_installdir(&target.steamapps_dir, app_id);
    let using_acf = from_acf.is_some();
    let candidate = if using_acf {
        from_acf
    } else {
        fetch_installdir(ctx, app_id)
    };
    log::info!(
        "SteamGame: resolving installdir for appId {app_id} from {}",
        if using_acf { "acf" } else { "pics" }
    );
    let installdir_fallback_used = candidate.as_deref().is_none_or(|c| js::trim(c).is_empty());
    let source = if using_acf {
        InstalldirSource::Acf
    } else {
        InstalldirSource::Pics
    };
    let installdir =
        sanitize_installdir_from(source, candidate.as_deref(), app_id, &target.steamapps_dir)?;
    Ok(InstallTarget {
        target_steamapps_dir: target.steamapps_dir.clone(),
        installdir,
        installdir_fallback_used,
    })
}

/// `/^\d{1,20}$/`: an id or size the ACF reader keeps.
fn is_acf_id(s: &str) -> bool {
    (1..=20).contains(&s.len()) && js::is_digits(s)
}

/// One installed depot of an ACF (`AcfInstalledDepot`). Every value is an exact digit string.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcfInstalledDepot {
    pub depot_id: String,
    pub manifest: String,
    pub size: String,
    /// The DLC app that owns this depot, when the ACF records one (never `0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dlc_app_id: Option<String>,
}

/// `readAcfInstalledDepots`' answer: the buildid and installed depots of one app's ACF.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcfInstalledDepots {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buildid: Option<String>,
    pub installed_depots: Vec<AcfInstalledDepot>,
}

/// The ACF path of `app_id` in `steamapps_dir` (`join(steamappsDir, appmanifest_<id>.acf)`).
fn acf_path(steamapps_dir: &Path, app_id: &str) -> std::path::PathBuf {
    steamapps_dir.join(format!("appmanifest_{app_id}.acf"))
}

/// `readAcfInstalledDepots`: `None` when the app id is not numeric, the ACF does not exist, or it exists
/// but does not parse (cannot tell, never an install with no depots). A depot whose id or manifest gid is
/// not a digit string is skipped (WR-05); a size that is not one reads `"0"`.
pub fn read_acf_installed_depots(steamapps_dir: &Path, app_id: &str) -> Option<AcfInstalledDepots> {
    if !js::is_digits(app_id) {
        return None;
    }
    let read = acf::read_acf(&acf_path(steamapps_dir, app_id));
    if !read.exists || !read.parsed {
        return None;
    }
    let record = read.record;
    let buildid = record
        .as_ref()
        .and_then(|r| r.buildid.clone())
        .filter(|b| is_acf_id(b));
    let installed_depots = record
        .map(|r| r.installed_depots)
        .unwrap_or_default()
        .into_iter()
        .filter(|d| is_acf_id(&d.depot_id) && is_acf_id(&d.manifest))
        .map(|d| AcfInstalledDepot {
            size: if is_acf_id(&d.size) {
                d.size
            } else {
                "0".to_string()
            },
            dlc_app_id: d.dlc_app_id.filter(|dlc| is_acf_id(dlc) && dlc != "0"),
            depot_id: d.depot_id,
            manifest: d.manifest,
        })
        .collect();
    Some(AcfInstalledDepots {
        buildid,
        installed_depots,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalising_drops_dots_and_pops_names_but_never_climbs_past_a_root() {
        assert_eq!(
            normalize_lexical(Path::new("/a/x/../b/./c/")),
            PathBuf::from("/a/b/c")
        );
        assert_eq!(normalize_lexical(Path::new("/../a")), PathBuf::from("/a"));
        assert_eq!(normalize_lexical(Path::new("../a")), PathBuf::from("../a"));
        assert_eq!(normalize_lexical(Path::new("a/..")), PathBuf::from("."));
    }

    #[test]
    fn reserved_windows_device_names_are_denylisted_in_any_case_with_any_extension() {
        for name in [
            "CON", "nul", "COM1", "LPT1.txt", "Aux.log", "prn", "com0", "LPT9", "CON .x",
        ] {
            assert!(is_denylisted(name), "{name} is a reserved device name");
        }
    }

    #[test]
    fn names_that_merely_start_with_a_reserved_stem_are_not_denylisted() {
        for name in [
            "CONSOLE", "COM10", "Nullify", "LPT", "COM", "xCON", "My.CON",
        ] {
            assert!(!is_denylisted(name), "{name} is an ordinary name");
        }
    }

    #[test]
    fn the_system_library_is_never_the_primary_by_accident() {
        let sys = Some(SYSTEM_STEAM_LIBRARY);
        assert_eq!(with_system_library(vec![], sys), Vec::<String>::new());
        assert_eq!(
            with_system_library(vec!["/home/u/.local/share/Steam".into()], sys),
            ["/home/u/.local/share/Steam", "/usr/share/steam"]
        );
        assert_eq!(
            with_system_library(vec!["/usr/share/steam".into(), "/mnt/lib".into()], sys),
            ["/usr/share/steam", "/mnt/lib"]
        );
        assert_eq!(
            with_system_library(vec!["/usr/share/steam/".into(), "/mnt/lib".into()], sys),
            ["/usr/share/steam/", "/mnt/lib"]
        );
        assert_eq!(
            with_system_library(vec!["/mnt/lib".into()], None),
            ["/mnt/lib"]
        );
    }

    #[test]
    fn an_acf_sourced_rejection_names_acf_and_a_pics_one_keeps_its_text() {
        let dir = Path::new("/s/steamapps");
        let acf = sanitize_installdir_from(InstalldirSource::Acf, Some(".."), "440", dir)
            .unwrap_err()
            .message;
        assert!(acf.contains("rejected unsafe ACF installdir") && acf.contains("traversal"));
        let pics = sanitize_installdir(Some(".."), "440", dir)
            .unwrap_err()
            .message;
        assert!(pics.contains("rejected unsafe PICS installdir") && pics.contains("traversal"));
    }

    #[test]
    fn a_fallback_name_replaces_each_utf16_unit_outside_the_safe_set() {
        assert_eq!(fallback_installdir_for("440"), "app_440");
        assert_eq!(fallback_installdir_for("../x"), "app____x");
        assert_eq!(fallback_installdir_for(""), "app_unknown");
        assert_eq!(fallback_installdir_for("a\u{1F600}"), "app_a__");
    }
}
