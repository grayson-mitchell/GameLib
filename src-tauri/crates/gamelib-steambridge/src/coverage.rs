//! Shim coverage and interface-version resolution (95-07), the Rust twin of
//! `bridge/shimCoverage.ts` and `bridge/interfaceVersions.ts`.
//!
//! The one place Rust answers "does the bridge shim cover this scan?": which imported symbols the shim
//! does not export, which required interface versions it does not serve, which of those a null object
//! answers (a stub) and which stay a miss, the export-set version stamped on a verdict, and the arch-scoped
//! "is this stored miss covered now" test the route reads. The tables it reads are generated
//! ([`crate::shim_tables`], `meta/gen_vtables.ts`); the small ones (`BARE_ACCESSOR_FAMILY`,
//! `CORE_STARTUP_FAMILIES`, the family spellings) are literals held equal to the TypeScript tables by the
//! coverage goldens (`tests/golden_coverage.rs`).
//!
//! Order matters and is kept as the TypeScript had it: `required` is an ordered list (a JS object keeps
//! insertion order), the missing list is unexported symbols, then unserved versions, then the version
//! problems verbatim.
//!
//! Pure: no I/O, no logging.

use std::collections::BTreeSet;

use sha2::{Digest, Sha256};

use crate::shim_tables::{
    ServedMode, SHIM64_EXPORTS, SHIM64_SERVED, SHIM86_EXPORTS, SHIM86_NULL_OBJECT_VERSIONS,
    SHIM86_SERVED,
};
use crate::verdict::ScanArch;

/// A served interface version as the generated tables spell it: (version, family, mode).
pub type ServedRow<'a> = (&'a str, &'a str, ServedMode);

/// `SHIM_X64_NULL_OBJECT_FALLBACK`: the Win64 shim answers an unserved version reached through runtime
/// lookup with a do-nothing object rather than reporting it missing (D-51-13, CR-03).
pub const SHIM_X64_NULL_OBJECT_FALLBACK: bool = true;

/// The bare accessor export (as it appears in an import table) to the family name the version-string
/// parsers use. The casing differs from the version-string family for the matchmaking pair on purpose.
pub const BARE_ACCESSOR_FAMILY: &[(&str, &str)] = &[
    ("SteamUser", "SteamUser"),
    ("SteamFriends", "SteamFriends"),
    ("SteamUtils", "SteamUtils"),
    ("SteamApps", "SteamApps"),
    ("SteamUserStats", "SteamUserStats"),
    ("SteamRemoteStorage", "SteamRemoteStorage"),
    ("SteamMatchmaking", "SteamMatchMaking"),
    ("SteamMatchmakingServers", "SteamMatchMakingServers"),
    ("SteamNetworking", "SteamNetworking"),
    ("SteamClient", "SteamClient"),
    ("SteamScreenshots", "SteamScreenshots"),
    ("SteamHTTP", "SteamHTTP"),
    ("SteamUGC", "SteamUGC"),
    ("SteamController", "SteamController"),
    ("SteamAppList", "SteamAppList"),
    ("SteamMusic", "SteamMusic"),
    ("SteamMusicRemote", "SteamMusicRemote"),
    ("SteamHTMLSurface", "SteamHTMLSurface"),
    ("SteamInventory", "SteamInventory"),
    ("SteamVideo", "SteamVideo"),
    ("SteamInput", "SteamInput"),
    ("SteamGameSearch", "SteamGameSearch"),
    ("SteamParentalSettings", "SteamParentalSettings"),
    ("SteamParties", "SteamParties"),
    ("SteamRemotePlay", "SteamRemotePlay"),
    ("SteamTimeline", "SteamTimeline"),
    ("SteamNetworkingSockets", "SteamNetworkingSockets"),
    ("SteamNetworkingUtils", "SteamNetworkingUtils"),
    ("SteamNetworkingMessages", "SteamNetworkingMessages"),
];

/// The family a bare accessor import belongs to, `None` for any other name.
pub fn bare_accessor_family(symbol: &str) -> Option<&'static str> {
    BARE_ACCESSOR_FAMILY
        .iter()
        .find(|(accessor, _)| *accessor == symbol)
        .map(|(_, family)| *family)
}

/// Importing any of these means the game resolves Steamworks interfaces at runtime rather than one bare
/// accessor per interface.
pub const RUNTIME_LOOKUP_SYMBOLS: &[&str] = &[
    "SteamInternal_CreateInterface",
    "SteamInternal_FindOrCreateUserInterface",
    "SteamInternal_FindOrCreateGameServerInterface",
    "SteamClient",
];

/// Families a game needs at startup (identity, app and ownership, stats, utils): a null object here makes
/// the game quit or fault, so a gap in one is blocking.
pub const CORE_STARTUP_FAMILIES: &[&str] = &[
    "SteamClient",
    "SteamUser",
    "SteamFriends",
    "SteamUtils",
    "SteamApps",
    "SteamUserStats",
];

/// `STEAM<NAME>_INTERFACE_VERSION0NN` macro name (between `STEAM` and `_INTERFACE`, with `STEAM`) to the
/// family name.
const MACRO_FAMILY: &[(&str, &str)] = &[
    ("STEAMAPPS", "SteamApps"),
    ("STEAMUSERSTATS", "SteamUserStats"),
    ("STEAMREMOTESTORAGE", "SteamRemoteStorage"),
    ("STEAMHTTP", "SteamHTTP"),
    ("STEAMSCREENSHOTS", "SteamScreenshots"),
    ("STEAMUGC", "SteamUGC"),
    ("STEAMAPPLIST", "SteamAppList"),
    ("STEAMMUSIC", "SteamMusic"),
    ("STEAMMUSICREMOTE", "SteamMusicRemote"),
    ("STEAMUNIFIEDMESSAGES", "SteamUnifiedMessages"),
    ("STEAMHTMLSURFACE", "SteamHTMLSurface"),
    ("STEAMINVENTORY", "SteamInventory"),
    ("STEAMVIDEO", "SteamVideo"),
    ("STEAMPARENTALSETTINGS", "SteamParentalSettings"),
    ("STEAMREMOTEPLAY", "SteamRemotePlay"),
    ("STEAMTIMELINE", "SteamTimeline"),
];

/// The `Steam<Family>0NN` CamelCase families accepted as a version string. An arbitrary CamelCase plus
/// three digits is never an interface version.
const CAMEL_CASE_FAMILIES: &[&str] = &[
    "SteamUser",
    "SteamFriends",
    "SteamUtils",
    "SteamMatchMaking",
    "SteamMatchMakingServers",
    "SteamNetworking",
    "SteamClient",
    "SteamController",
    "SteamGameServer",
    "SteamGameServerStats",
    "SteamContentServer",
    "SteamParentalSettings",
    "SteamAppList",
    "SteamMatchGameSearch",
    "SteamParties",
];

/// CamelCase version-string prefix to family where the two spellings differ.
const CAMEL_FAMILY_ALIAS: &[(&str, &str)] = &[("SteamMatchGameSearch", "SteamGameSearch")];

// ---------------------------------------------------------------------------------------------
// Interface-version resolution (`interfaceVersions.ts`)
// ---------------------------------------------------------------------------------------------

/// `usesRuntimeInterfaceLookup`: the game resolves interfaces at runtime (`SteamInternal_CreateInterface`,
/// the `FindOrCreate*Interface` pair, or the generic `SteamClient` accessor).
pub fn uses_runtime_interface_lookup(symbols: &[String]) -> bool {
    symbols
        .iter()
        .any(|symbol| RUNTIME_LOOKUP_SYMBOLS.contains(&symbol.as_str()))
}

/// `Some(key)` when `version` is `<KEY>_INTERFACE_(VERSION_?|V)\d{3}` with `KEY` one or more `A-Z`.
fn macro_key(version: &str) -> Option<&str> {
    let (key, rest) = version.split_once('_')?;
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let rest = rest.strip_prefix("INTERFACE_")?;
    let digits = if let Some(after) = rest.strip_prefix("VERSION") {
        after.strip_prefix('_').unwrap_or(after)
    } else {
        rest.strip_prefix('V')?
    };
    (digits.len() == 3 && digits.bytes().all(|b| b.is_ascii_digit())).then_some(key)
}

/// `Some(letters)` when `version` is `[A-Za-z]+\d{3}`.
fn camel_key(version: &str) -> Option<&str> {
    let split = version.len().checked_sub(3)?;
    if !version.is_char_boundary(split) {
        return None;
    }
    let (letters, digits) = version.split_at(split);
    (!letters.is_empty()
        && letters.bytes().all(|b| b.is_ascii_alphabetic())
        && digits.bytes().all(|b| b.is_ascii_digit()))
    .then_some(letters)
}

/// `familyOfInterfaceVersion`: the family a version string belongs to, `None` for an unknown macro name
/// or an unrecognised CamelCase family. A string with the macro shape never falls through to the
/// CamelCase test.
pub fn family_of_interface_version(version: &str) -> Option<&'static str> {
    if let Some(key) = macro_key(version) {
        return MACRO_FAMILY
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, family)| *family);
    }
    let key = camel_key(version)?;
    let family = CAMEL_CASE_FAMILIES.iter().find(|family| **family == key)?;
    Some(
        CAMEL_FAMILY_ALIAS
            .iter()
            .find(|(alias, _)| alias == family)
            .map_or(*family, |(_, real)| *real),
    )
}

/// The request pools after Mono's Managed versions are weighed in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionPool {
    pub dll_versions: Vec<String>,
    pub exe_versions: Vec<String>,
}

/// `selectInterfaceVersionPool`: a Mono title's Managed versions, when it has any, alone form the pool
/// (the original Valve dll carries many versions per family and would make every family ambiguous).
pub fn select_interface_version_pool(
    managed_versions: Option<&[String]>,
    dll_versions: &[String],
    exe_versions: &[String],
) -> VersionPool {
    match managed_versions {
        Some(managed) if !managed.is_empty() => VersionPool {
            dll_versions: Vec::new(),
            exe_versions: managed.to_vec(),
        },
        _ => VersionPool {
            dll_versions: dll_versions.to_vec(),
            exe_versions: exe_versions.to_vec(),
        },
    }
}

/// What [`resolve_required_interface_versions`] answers: the exact version each family needs, in the
/// order the families were met, and the named problems (`<family>@unknown-version`,
/// `<family>@ambiguous(v1,v2)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequiredVersions {
    pub required: Vec<(String, String)>,
    pub problems: Vec<String>,
}

/// `resolveRequiredInterfaceVersions`. A normal game walks its imported bare accessors; a runtime-lookup
/// game resolves every known family found anywhere in the pool. A family with no version string is
/// `<family>@unknown-version`; one with more than one distinct string is `<family>@ambiguous(..)` (sorted);
/// neither adds to `required`.
pub fn resolve_required_interface_versions(
    imported_symbols: &[String],
    dll_versions: &[String],
    exe_versions: &[String],
) -> RequiredVersions {
    // Families in the order their first version string was met, each with its distinct versions.
    let mut by_family: Vec<(&'static str, BTreeSet<&str>)> = Vec::new();
    for version in dll_versions.iter().chain(exe_versions.iter()) {
        let Some(family) = family_of_interface_version(version) else {
            continue;
        };
        match by_family.iter_mut().find(|(name, _)| *name == family) {
            Some((_, versions)) => {
                versions.insert(version);
            }
            None => by_family.push((family, BTreeSet::from([version.as_str()]))),
        }
    }

    let mut required: Vec<(String, String)> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    let mut resolve = |family: &str| {
        let versions = by_family
            .iter()
            .find(|(name, _)| *name == family)
            .map(|(_, versions)| versions);
        match versions {
            Some(versions) if versions.len() == 1 => {
                if let Some(only) = versions.iter().next() {
                    required.push((family.to_string(), (*only).to_string()));
                }
            }
            Some(versions) if versions.len() > 1 => {
                let joined = versions.iter().copied().collect::<Vec<_>>().join(",");
                problems.push(format!("{family}@ambiguous({joined})"));
            }
            _ => problems.push(format!("{family}@unknown-version")),
        }
    };

    if uses_runtime_interface_lookup(imported_symbols) {
        for (family, _) in &by_family {
            resolve(family);
        }
    } else {
        let mut families: Vec<&'static str> = Vec::new();
        for symbol in imported_symbols {
            if let Some(family) = bare_accessor_family(symbol) {
                if !families.contains(&family) {
                    families.push(family);
                }
            }
        }
        for family in families {
            resolve(family);
        }
    }
    RequiredVersions { required, problems }
}

// ---------------------------------------------------------------------------------------------
// The coverage sets and the evaluation (`shimCoverage.ts`)
// ---------------------------------------------------------------------------------------------

/// Every set a coverage check reads, as explicit parameters so a test can vary any one of them.
#[derive(Clone, Copy, Debug)]
pub struct CoverageSets<'a> {
    pub x86_exports: &'a [&'a str],
    pub x64_exports: &'a [&'a str],
    pub x86_served: &'a [ServedRow<'a>],
    pub x64_served: &'a [ServedRow<'a>],
    pub x64_null_object_fallback: bool,
    /// The versions the x86 shim answers with a per-version null object. Empty means no x86 fallback.
    pub x86_null_object_versions: &'a [&'a str],
}

/// The real, current sets.
pub fn real_sets() -> CoverageSets<'static> {
    CoverageSets {
        x86_exports: SHIM86_EXPORTS,
        x64_exports: SHIM64_EXPORTS,
        x86_served: SHIM86_SERVED,
        x64_served: SHIM64_SERVED,
        x64_null_object_fallback: SHIM_X64_NULL_OBJECT_FALLBACK,
        x86_null_object_versions: SHIM86_NULL_OBJECT_VERSIONS,
    }
}

impl<'a> CoverageSets<'a> {
    fn exports(&self, arch: ScanArch) -> &'a [&'a str] {
        match arch {
            ScanArch::X86 => self.x86_exports,
            ScanArch::X64 => self.x64_exports,
        }
    }

    fn served(&self, arch: ScanArch) -> &'a [ServedRow<'a>] {
        match arch {
            ScanArch::X86 => self.x86_served,
            ScanArch::X64 => self.x64_served,
        }
    }
}

/// What a coverage check is asked.
#[derive(Clone, Copy, Debug)]
pub struct CoverageInput<'a> {
    pub arch: ScanArch,
    /// Every imported symbol, bare accessors included.
    pub symbols: &'a [String],
    /// family to exact required interface version, in the order [`resolve_required_interface_versions`]
    /// answered them.
    pub required_interface_versions: &'a [(String, String)],
    /// `unknown-version` and `ambiguous` problems, appended verbatim to the missing list: a named
    /// problem is never dropped and never covered by a later shim release.
    pub version_problems: &'a [String],
}

/// What a coverage check answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coverage {
    pub missing_symbols: Vec<String>,
    pub stubbed_interfaces: Vec<String>,
}

/// `isNullObjectEligible` over explicit sets: runtime lookup and not a bare accessor of the family. x64
/// answers any unserved version with the null object; x86 only a version in its null-object list.
fn null_object_eligible(
    sets: &CoverageSets<'_>,
    arch: ScanArch,
    symbols: &[String],
    family: &str,
    version: &str,
) -> bool {
    let reached_bare = symbols
        .iter()
        .any(|symbol| bare_accessor_family(symbol) == Some(family));
    if !uses_runtime_interface_lookup(symbols) || reached_bare {
        return false;
    }
    match arch {
        ScanArch::X64 => sets.x64_null_object_fallback,
        ScanArch::X86 => sets.x86_null_object_versions.contains(&version),
    }
}

/// `evaluateShimCoverageWith`: symbols the arch does not export, then unserved required versions (a stub
/// when a null object answers, a miss otherwise), then the version problems.
pub fn evaluate_shim_coverage_with(sets: &CoverageSets<'_>, input: &CoverageInput<'_>) -> Coverage {
    let exports = sets.exports(input.arch);
    let served = sets.served(input.arch);
    let mut missing_symbols: Vec<String> = Vec::new();
    let mut stubbed_interfaces: Vec<String> = Vec::new();

    for symbol in input.symbols {
        if !exports.contains(&symbol.as_str()) {
            missing_symbols.push(symbol.clone());
        }
    }
    for (family, version) in input.required_interface_versions {
        match served.iter().find(|(v, _, _)| *v == version) {
            None => {
                if null_object_eligible(sets, input.arch, input.symbols, family, version) {
                    stubbed_interfaces.push(family.clone());
                } else {
                    missing_symbols.push(version.clone());
                }
            }
            Some((_, served_family, ServedMode::Stub)) => {
                stubbed_interfaces.push((*served_family).to_string());
            }
            Some((_, _, ServedMode::Wire)) => {}
        }
    }
    missing_symbols.extend(input.version_problems.iter().cloned());
    Coverage {
        missing_symbols,
        stubbed_interfaces,
    }
}

/// `evaluateShimCoverage`: [`evaluate_shim_coverage_with`] over the real sets.
pub fn evaluate_shim_coverage(input: &CoverageInput<'_>) -> Coverage {
    evaluate_shim_coverage_with(&real_sets(), input)
}

/// `findUnservableInterfaceVersions`: required versions the shim cannot truthfully serve. A version
/// counts when it is not served (any mode) and it would be answered NULL, or a null object answers it
/// while the shim serves a different version of the same family (version skew). A version a null object
/// answers where the shim serves no version of the family at all is the designed fallback and does not
/// count. Entry order, de-duplicated.
pub fn find_unservable_interface_versions(
    arch: ScanArch,
    symbols: &[String],
    required_interface_versions: &[(String, String)],
) -> Vec<String> {
    let sets = real_sets();
    let served = sets.served(arch);
    let mut out: Vec<String> = Vec::new();
    for (family, version) in required_interface_versions {
        if served.iter().any(|(v, _, _)| *v == version) {
            continue;
        }
        if null_object_eligible(&sets, arch, symbols, family, version)
            && !served.iter().any(|(_, f, _)| *f == family)
        {
            continue;
        }
        if !out.contains(version) {
            out.push(version.clone());
        }
    }
    out
}

/// The gaps that block placement and the ones that are merely non-core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnservableClasses {
    pub blocking: Vec<String>,
    pub non_core: Vec<String>,
}

/// `classifyUnservableInterfaceVersions`: a gap is blocking when its family is a core startup family or
/// the shim would answer it NULL (a NULL fails context init); everything else a null object answers, so
/// the shim is placed and the gap still named. An unknown family counts as non-core. Entry order,
/// de-duplicated.
pub fn classify_unservable_interface_versions(
    arch: ScanArch,
    symbols: &[String],
    required_interface_versions: &[(String, String)],
) -> UnservableClasses {
    let sets = real_sets();
    let unservable = find_unservable_interface_versions(arch, symbols, required_interface_versions);
    let mut blocking: Vec<String> = Vec::new();
    let mut non_core: Vec<String> = Vec::new();
    for (family, version) in required_interface_versions {
        if !unservable.contains(version) {
            continue;
        }
        let is_blocking = CORE_STARTUP_FAMILIES.contains(&family.as_str())
            || !null_object_eligible(&sets, arch, symbols, family, version);
        if is_blocking {
            if !blocking.contains(version) {
                blocking.push(version.clone());
            }
        } else if !non_core.contains(version) && !blocking.contains(version) {
            non_core.push(version.clone());
        }
    }
    UnservableClasses { blocking, non_core }
}

// ---------------------------------------------------------------------------------------------
// Runner strings and the export-set version
// ---------------------------------------------------------------------------------------------

const STEAM_API_PREFIX: &[u8] = b"SteamAPI_";

/// `extractSteamApiNames`: every `SteamAPI_[A-Za-z0-9_]{2,}` identifier in a PE image (the bytes read as
/// Latin-1, so a non-ASCII byte never belongs to a name). The match is greedy and non-overlapping.
pub fn extract_steam_api_names(image: &[u8]) -> BTreeSet<String> {
    let is_name_byte = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut names = BTreeSet::new();
    let mut at = 0;
    while at + STEAM_API_PREFIX.len() <= image.len() {
        if image[at..].starts_with(STEAM_API_PREFIX) {
            let start = at + STEAM_API_PREFIX.len();
            let mut end = start;
            while end < image.len() && is_name_byte(image[end]) {
                end += 1;
            }
            if end - start >= 2 {
                // Every byte of the name is ASCII.
                names.insert(String::from_utf8_lossy(&image[at..end]).into_owned());
                at = end;
                continue;
            }
        }
        at += 1;
    }
    names
}

/// `findRunnerUnservedExports`: the `SteamAPI_*` names a runtime-loaded runner carries that the arch's
/// shim does not export, sorted. With `original_exports` (the game's own steam_api, strings pass) the
/// result is narrowed to names the original actually exports; an empty set keeps nothing.
pub fn find_runner_unserved_exports(
    arch: ScanArch,
    runner_names: &BTreeSet<String>,
    original_exports: Option<&BTreeSet<String>>,
) -> Vec<String> {
    let served = real_sets().exports(arch);
    runner_names
        .iter()
        .filter(|name| !served.contains(&name.as_str()))
        .filter(|name| original_exports.is_none_or(|original| original.contains(*name)))
        .cloned()
        .collect()
}

/// What [`export_set_version`] hashes.
#[derive(Clone, Copy, Debug)]
pub struct ExportSetInputs<'a> {
    pub x86_exports: &'a [&'a str],
    pub x64_exports: &'a [&'a str],
    pub x86_served: &'a [ServedRow<'a>],
    pub x64_served: &'a [ServedRow<'a>],
    pub x64_null_object_fallback: bool,
    pub x86_null_object_versions: &'a [&'a str],
}

impl<'a> From<&CoverageSets<'a>> for ExportSetInputs<'a> {
    fn from(sets: &CoverageSets<'a>) -> Self {
        ExportSetInputs {
            x86_exports: sets.x86_exports,
            x64_exports: sets.x64_exports,
            x86_served: sets.x86_served,
            x64_served: sets.x64_served,
            x64_null_object_fallback: sets.x64_null_object_fallback,
            x86_null_object_versions: sets.x86_null_object_versions,
        }
    }
}

fn sorted_joined(names: &[&str]) -> String {
    let mut sorted: Vec<&str> = names.to_vec();
    sorted.sort_unstable();
    sorted.join(",")
}

fn served_entries(rows: &[ServedRow<'_>]) -> Vec<String> {
    rows.iter()
        .map(|(version, family, mode)| {
            let mode = match mode {
                ServedMode::Wire => "wire",
                ServedMode::Stub => "stub",
            };
            format!("{version}:{family}:{mode}")
        })
        .collect()
}

/// `computeExportSetVersion`: the first 12 hex characters of the sha256 over the sorted x86 exports, `|`,
/// the sorted x64 exports, `|`, every served `version:family:mode` of both arches sorted together, `|`, the
/// x64 fallback flag, and (only when not empty) `|` and the sorted x86 null-object versions. Stamped on a
/// persisted verdict for diagnostics; a later shim that covers a missing symbol changes it.
pub fn export_set_version(inputs: &ExportSetInputs<'_>) -> String {
    let mut served: Vec<String> = served_entries(inputs.x86_served);
    served.extend(served_entries(inputs.x64_served));
    served.sort_unstable();
    let x86_null = sorted_joined(inputs.x86_null_object_versions);
    let mut payload = format!(
        "{}|{}|{}|{}",
        sorted_joined(inputs.x86_exports),
        sorted_joined(inputs.x64_exports),
        served.join(","),
        inputs.x64_null_object_fallback
    );
    if !x86_null.is_empty() {
        payload.push('|');
        payload.push_str(&x86_null);
    }
    let digest = Sha256::digest(payload.as_bytes());
    digest
        .iter()
        .take(6)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// `SHIM_EXPORT_SET_VERSION`: the real, current export-set version.
pub fn shim_export_set_version() -> String {
    export_set_version(&ExportSetInputs::from(&real_sets()))
}

// ---------------------------------------------------------------------------------------------
// The persisted-verdict test
// ---------------------------------------------------------------------------------------------

/// The entries of `missing` the SCANNED arch's shim still does not cover (CR-01: arch-scoped, an x86 miss
/// of an x64-only symbol never auto-clears). An entry is covered iff the arch's export set or its served
/// versions contain it; a differently shaped entry (`SteamUser@unknown-version`) matches neither and is
/// never covered.
pub fn uncovered(arch: ScanArch, missing: &[String]) -> Vec<String> {
    let sets = real_sets();
    let exports = sets.exports(arch);
    let served = sets.served(arch);
    missing
        .iter()
        .filter(|entry| {
            !exports.contains(&entry.as_str()) && !served.iter().any(|(v, _, _)| v == entry)
        })
        .cloned()
        .collect()
}

/// `isScanVerdictNowCovered`: every stored missing entry is covered now. Only the stored list is
/// re-tested, never a re-scan.
pub fn is_scan_verdict_now_covered(arch: ScanArch, missing: &[String]) -> bool {
    uncovered(arch, missing).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn route_scan_coverage_is_arch_scoped() {
        assert!(is_scan_verdict_now_covered(
            ScanArch::X86,
            &names(&["SteamAPI_Init"])
        ));
        assert!(is_scan_verdict_now_covered(ScanArch::X86, &[]));
        assert!(!is_scan_verdict_now_covered(
            ScanArch::X86,
            &names(&["SteamAPI_OracleNeverExported"])
        ));
        assert_eq!(
            uncovered(
                ScanArch::X64,
                &names(&["SteamAPI_Init", "SteamUser@unknown-version", "SteamUser023"])
            ),
            names(&["SteamUser@unknown-version"])
        );
    }

    #[test]
    fn family_spelling_follows_the_two_shapes() {
        assert_eq!(
            family_of_interface_version("STEAMAPPS_INTERFACE_VERSION004"),
            Some("SteamApps")
        );
        assert_eq!(
            family_of_interface_version("STEAMHTMLSURFACE_INTERFACE_VERSION_005"),
            Some("SteamHTMLSurface")
        );
        assert_eq!(
            family_of_interface_version("STEAMINVENTORY_INTERFACE_V003"),
            Some("SteamInventory")
        );
        assert_eq!(
            family_of_interface_version("SteamMatchGameSearch001"),
            Some("SteamGameSearch")
        );
        // A macro shape with an unknown name never falls through to the CamelCase test.
        assert_eq!(
            family_of_interface_version("STEAMFOO_INTERFACE_VERSION001"),
            None
        );
        assert_eq!(family_of_interface_version("SteamUser0161"), None);
        assert_eq!(family_of_interface_version("SteamUser16"), None);
        assert_eq!(family_of_interface_version(""), None);
        // Non-ASCII near the split must not panic.
        assert_eq!(family_of_interface_version("Steam\u{e9}\u{e9}01"), None);
    }

    #[test]
    fn extract_names_is_greedy_and_non_overlapping() {
        let got = extract_steam_api_names(b"SteamAPI_SteamAPI_Foo SteamAPI_X SteamAPI_Yy");
        assert_eq!(
            got.into_iter().collect::<Vec<_>>(),
            vec![
                "SteamAPI_SteamAPI_Foo".to_string(),
                "SteamAPI_Yy".to_string()
            ]
        );
    }

    #[test]
    fn the_x86_null_object_list_decides_x86_stubs() {
        let symbols = names(&["SteamInternal_CreateInterface", "SteamAPI_Init"]);
        let required = pairs(&[("SteamHTTP", "STEAMHTTP_INTERFACE_VERSION003")]);
        let input = CoverageInput {
            arch: ScanArch::X86,
            symbols: &symbols,
            required_interface_versions: &required,
            version_problems: &[],
        };
        let real = evaluate_shim_coverage(&input);
        let mut sets = real_sets();
        sets.x86_null_object_versions = &[];
        let none = evaluate_shim_coverage_with(&sets, &input);
        assert_eq!(real.stubbed_interfaces, vec!["SteamHTTP".to_string()]);
        assert_eq!(none.missing_symbols, vec!["STEAMHTTP_INTERFACE_VERSION003"]);
    }
}
