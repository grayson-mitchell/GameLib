//! Thin front end over `gamelib_steambridge`. No bridge logic, no environment reads; a file is read only
//! through the library, from a path an argument names.
//!
//! `--list`             print the op names as a JSON array, sorted
//! `<op> <json-object>` run one op; result on stdout (exit 0), error on stderr (exit 2)
//! anything else        usage on stderr (exit 64)
//!
//! The ops are the ones the bridge census (95-12, `meta/bridgeCensus.ts`) needs to read the same Rust walk,
//! coverage and reader code install and launch use, so it never carries a second reading of any of them:
//!
//! - `coverage_evaluate`: the interface-version pool, the required versions and the shim coverage, in one answer.
//! - `drm_evidence`: the DRM-mode launch segment and evidence the census reads out of its app logs (97.1-02). It takes
//!   file paths and sizes, never log text (argv is bounded and the census reads up to 12 logs of 32 MiB), and reads each
//!   file itself, through the library, `O_NOFOLLOW`, as a regular file, from the trailing bytes ending at the size named.
//! - `effective_arch`, `interface_versions`: the two PE readers.
//! - `importer_pes`, `managed_scan`, `runtime_dlls`, `unreal_layout`, `walk_root`: the install-tree walks.
//! - `managed_partition`, `runtime_lookup`, `shim_exports`: the three small pure questions the classifier asks.
//! - `verdict_parse`: what `parse_bridge_verdict` makes of a raw `.bridge` record.
//!
//! Every op refuses a member it does not know. A bad argument is one fixed word on stderr (`<op>:bad-args`,
//! `<op>:unknown-op`), never the argument or a path, and nothing here logs. A cap a walk hit comes back as
//! the fixed reason word of its `WalkWarning` (`importer-pe-cap`, `managed-cap`), never its message, which
//! names a path. No op writes.

use gamelib_steambridge::coverage::{
    evaluate_shim_coverage, resolve_required_interface_versions, select_interface_version_pool,
    uses_runtime_interface_lookup, CoverageInput,
};
use gamelib_steambridge::drm::trace::{
    drm_app_log_segment_for, extract_drm_evidence, read_app_log_tail, score_legacy_p2p_join,
    segment_text, AppLogText, DrmEvidence, DrmSegment, MAX_APP_LOG_FILES,
};
use gamelib_steambridge::originals::read_versions_or_empty;
use gamelib_steambridge::prod::InProcessScans;
use gamelib_steambridge::shim_tables::{SHIM64_EXPORTS, SHIM86_EXPORTS};
use gamelib_steambridge::verdict::{parse_bridge_verdict, ScanArch};
use gamelib_steambridge::walk::{
    find_runtime_loaded_steam_api_dlls, find_steam_api_importer_pes, find_unreal_layout,
    partition_managed_imports, read_file_effective_arch, resolve_walk_root, scan_managed_steam_api,
    served_families_for, ManagedScanResult, WalkWarning, IL2CPP_REASON,
};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::process::exit;

const USAGE: &str = "usage: gamelib-steambridge-cli --list | <op> <json-object>";

/// Every op the CLI runs, sorted.
const CLI_OPS: &[&str] = &[
    "coverage_evaluate",
    "drm_evidence",
    "effective_arch",
    "importer_pes",
    "interface_versions",
    "managed_partition",
    "managed_scan",
    "runtime_dlls",
    "runtime_lookup",
    "shim_exports",
    "unreal_layout",
    "verdict_parse",
    "walk_root",
];

/// The members of one op's argument object, read with the refusals every op shares: a member the op does
/// not list is refused, and a member of the wrong type is `bad-args`.
struct Args<'a> {
    op: &'a str,
    map: &'a Map<String, Value>,
}

impl<'a> Args<'a> {
    /// `map`'s members must all be in `allowed`.
    fn new(op: &'a str, map: &'a Map<String, Value>, allowed: &[&str]) -> Result<Self, String> {
        let args = Args { op, map };
        if map.keys().any(|key| !allowed.contains(&key.as_str())) {
            return Err(args.bad());
        }
        Ok(args)
    }

    fn bad(&self) -> String {
        format!("{}:bad-args", self.op)
    }

    /// A member that is present and not `null`.
    fn get(&self, key: &str) -> Option<&'a Value> {
        self.map.get(key).filter(|v| !v.is_null())
    }

    fn string(&self, key: &str) -> Result<&'a str, String> {
        self.get(key)
            .and_then(Value::as_str)
            .ok_or_else(|| self.bad())
    }

    fn opt_string(&self, key: &str) -> Result<Option<&'a str>, String> {
        match self.get(key) {
            None => Ok(None),
            Some(v) => v.as_str().map(Some).ok_or_else(|| self.bad()),
        }
    }

    /// A required, non-empty path.
    fn path(&self, key: &str) -> Result<PathBuf, String> {
        match self.string(key)? {
            "" => Err(self.bad()),
            text => Ok(PathBuf::from(text)),
        }
    }

    fn opt_bool(&self, key: &str) -> Result<bool, String> {
        match self.get(key) {
            None => Ok(false),
            Some(v) => v.as_bool().ok_or_else(|| self.bad()),
        }
    }

    /// A required list of strings.
    fn strings(&self, key: &str) -> Result<Vec<String>, String> {
        self.get(key)
            .map(|v| self.string_list(v))
            .unwrap_or_else(|| Err(self.bad()))
    }

    /// A list of strings that may be absent (then empty).
    fn opt_strings(&self, key: &str) -> Result<Vec<String>, String> {
        self.get(key)
            .map(|v| self.string_list(v))
            .unwrap_or_else(|| Ok(Vec::new()))
    }

    fn string_list(&self, value: &Value) -> Result<Vec<String>, String> {
        value
            .as_array()
            .ok_or_else(|| self.bad())?
            .iter()
            .map(|item| item.as_str().map(str::to_string).ok_or_else(|| self.bad()))
            .collect()
    }

    fn arch(&self, key: &str) -> Result<ScanArch, String> {
        arch_from(self.string(key)?).ok_or_else(|| self.bad())
    }
}

fn arch_from(word: &str) -> Option<ScanArch> {
    match word {
        "x86" => Some(ScanArch::X86),
        "x64" => Some(ScanArch::X64),
        _ => None,
    }
}

fn arch_word(arch: ScanArch) -> &'static str {
    match arch {
        ScanArch::X86 => "x86",
        ScanArch::X64 => "x64",
    }
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn reasons(warnings: &[WalkWarning]) -> Vec<&'static str> {
    warnings.iter().map(WalkWarning::reason).collect()
}

/// `coverage_evaluate`: `{ arch, symbols, pool: { managedVersions?, dllVersions?, exeVersions? },
/// versionProblems? }`. Selects the version pool (a Mono title's Managed versions alone, when it has any),
/// resolves the required versions, and evaluates the shim coverage over them. `versionProblems` are the ones
/// the caller wants appended to the missing list, verbatim; the problems the resolution itself found are
/// answered under `problems` and never appended, so a caller that treats them as their own class reads both.
fn coverage_evaluate(map: &Map<String, Value>) -> Result<Value, String> {
    let args = Args::new(
        "coverage_evaluate",
        map,
        &["arch", "symbols", "pool", "versionProblems"],
    )?;
    let arch = args.arch("arch")?;
    let symbols = args.strings("symbols")?;
    let version_problems = args.opt_strings("versionProblems")?;
    let pool = args
        .get("pool")
        .and_then(Value::as_object)
        .ok_or_else(|| args.bad())?;
    let pool_args = Args::new(
        "coverage_evaluate",
        pool,
        &["managedVersions", "dllVersions", "exeVersions"],
    )?;
    let managed = pool_args
        .get("managedVersions")
        .map(|v| pool_args.string_list(v))
        .transpose()?;
    let selected = select_interface_version_pool(
        managed.as_deref(),
        &pool_args.opt_strings("dllVersions")?,
        &pool_args.opt_strings("exeVersions")?,
    );
    let resolved = resolve_required_interface_versions(
        &symbols,
        &selected.dll_versions,
        &selected.exe_versions,
    );
    let coverage = evaluate_shim_coverage(&CoverageInput {
        arch,
        symbols: &symbols,
        required_interface_versions: &resolved.required,
        version_problems: &version_problems,
    });
    // `required` is a list of [family, version] pairs: the order the families were met decides the order of
    // a coverage answer, and a JSON object would not keep it.
    Ok(json!({
        "required": resolved.required,
        "problems": resolved.problems,
        "missingSymbols": coverage.missing_symbols,
        "stubbedInterfaces": coverage.stubbed_interfaces,
    }))
}

/// `drm_evidence`: `{ appId, files: [{ path, mtimeMs, size }], from?: { fileIndex, lineIndex } }` ->
/// `{ segment, evidence, legacyP2p }`.
///
/// `files` are the census's `gamelib.log*` files in the order it lists them (at most 12), each an absolute path, the
/// mtime the census observed and the size it read to. Each file is read here, through the library: opened `O_NOFOLLOW` as
/// a regular file, the trailing `min(size, 32 MiB)` bytes ending at `size`, decoded lossily. A link, a file that is not
/// regular, one that vanished or one now shorter than `size` contributes no text (its slot stays, so the indexes the
/// census holds stay true). Nothing is written and nothing is logged.
///
/// `segment` is where the launch segment starts (`{ fileIndex, lineIndex }`, an index into `files`) or `null` when no file
/// holds an anchor for `appId`; with `from` the segment is `from` itself. `evidence` is the DRM evidence over the segment's
/// text (empty when there is no segment) and `legacyP2p` the D-08a score over its game P2P events.
fn drm_evidence(map: &Map<String, Value>) -> Result<Value, String> {
    let args = Args::new("drm_evidence", map, &["appId", "files", "from"])?;
    let app_id = args.string("appId")?;
    if app_id.is_empty() || app_id.len() > 10 || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(args.bad());
    }
    let listed = args
        .get("files")
        .and_then(Value::as_array)
        .filter(|files| files.len() <= MAX_APP_LOG_FILES)
        .ok_or_else(|| args.bad())?;
    let mut files = Vec::with_capacity(listed.len());
    for entry in listed {
        let member = entry.as_object().ok_or_else(|| args.bad())?;
        let member = Args::new("drm_evidence", member, &["path", "mtimeMs", "size"])?;
        let path = member.path("path")?;
        let mtime_ms = member
            .get("mtimeMs")
            .and_then(Value::as_f64)
            .filter(|mtime| mtime.is_finite())
            .ok_or_else(|| args.bad())?;
        let size = member
            .get("size")
            .and_then(Value::as_u64)
            .ok_or_else(|| args.bad())?;
        if !path.is_absolute() {
            return Err(args.bad());
        }
        files.push(AppLogText {
            mtime_ms,
            text: read_app_log_tail(&path, size).unwrap_or_default(),
        });
    }
    let from = match args.get("from") {
        None => None,
        Some(value) => {
            let at = value.as_object().ok_or_else(|| args.bad())?;
            let at = Args::new("drm_evidence", at, &["fileIndex", "lineIndex"])?;
            let index = |key: &str| {
                at.get(key)
                    .and_then(Value::as_u64)
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or_else(|| args.bad())
            };
            let segment = DrmSegment {
                file_index: index("fileIndex")?,
                line_index: index("lineIndex")?,
            };
            if segment.file_index >= files.len() {
                return Err(args.bad());
            }
            Some(segment)
        }
    };
    let segment = from.or_else(|| drm_app_log_segment_for(app_id, &files));
    let evidence = segment.as_ref().map_or_else(DrmEvidence::empty, |at| {
        extract_drm_evidence(app_id, &segment_text(&files, at))
    });
    let legacy_p2p = score_legacy_p2p_join(&evidence.game_p2p);
    Ok(json!({ "segment": segment, "evidence": evidence, "legacyP2p": legacy_p2p }))
}

/// `effective_arch`: `{ path }` -> `{ arch }`, `null` for a non-PE or any read error.
fn effective_arch(map: &Map<String, Value>) -> Result<Value, String> {
    let args = Args::new("effective_arch", map, &["path"])?;
    let arch = read_file_effective_arch(&args.path("path")?);
    Ok(json!({ "arch": arch.map(arch_word) }))
}

/// `interface_versions`: `{ path, managed? }` -> `{ versions }`, no versions on any read failure. `managed`
/// reads the UTF-16 constants of a managed assembly, the default the ones of a native binary.
fn interface_versions(map: &Map<String, Value>) -> Result<Value, String> {
    let args = Args::new("interface_versions", map, &["path", "managed"])?;
    let path = args.path("path")?;
    let versions = if args.opt_bool("managed")? {
        gamelib_scan::interface_versions::read_managed_interface_version_strings(
            &path,
            gamelib_scan::interface_versions::DEFAULT_MAX_BYTES,
        )
    } else {
        read_versions_or_empty(&path)
    };
    Ok(json!({ "versions": versions }))
}

/// `importer_pes`: `{ root, excludePath, appId, priorityPaths? }` -> `{ importers, warnings }`. The walk's PE
/// scans run in process through `gamelib-scan`.
fn importer_pes(map: &Map<String, Value>) -> Result<Value, String> {
    let args = Args::new(
        "importer_pes",
        map,
        &["root", "excludePath", "appId", "priorityPaths"],
    )?;
    let priority: Vec<PathBuf> = args
        .opt_strings("priorityPaths")?
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let mut warnings = Vec::new();
    let found = find_steam_api_importer_pes(
        &InProcessScans,
        args.string("appId")?,
        &args.path("root")?,
        &args.path("excludePath")?,
        &priority,
        &mut |warning| warnings.push(warning),
    );
    let importers: Vec<Value> = found
        .iter()
        .map(|pe| {
            json!({
                "path": path_text(&pe.path),
                "arch": arch_word(pe.arch),
                "symbols": pe.symbols,
                "delaySymbols": pe.delay_symbols,
            })
        })
        .collect();
    Ok(json!({ "importers": importers, "warnings": reasons(&warnings) }))
}

/// `managed_partition`: `{ names, arch }` -> `{ required, unservedFamilyCount }`: the managed imports the
/// shim must cover for `arch` and the count of the ones of a family it does not serve.
fn managed_partition(map: &Map<String, Value>) -> Result<Value, String> {
    let args = Args::new("managed_partition", map, &["names", "arch"])?;
    let partition = partition_managed_imports(
        &args.strings("names")?,
        served_families_for(args.arch("arch")?),
    );
    Ok(json!({
        "required": partition.required,
        "unservedFamilyCount": partition.unserved_family_count,
    }))
}

/// `managed_scan`: `{ bottleDir, exePath, arch }` -> `{ kind, ... , warnings }`; `kind` is `mono` (with its
/// counts, the imported `steam_api` names for `arch` and the interface-version constants), `il2cpp` or `none`.
fn managed_scan(map: &Map<String, Value>) -> Result<Value, String> {
    let args = Args::new("managed_scan", map, &["bottleDir", "exePath", "arch"])?;
    let mut warnings = Vec::new();
    let scanned = scan_managed_steam_api(
        &args.path("exePath")?,
        &args.path("bottleDir")?,
        args.arch("arch")?,
        &mut |warning| warnings.push(warning),
    );
    let warnings = reasons(&warnings);
    Ok(match scanned {
        ManagedScanResult::Mono {
            assemblies,
            unparsed,
            symbols,
            version_strings,
        } => json!({
            "kind": "mono",
            "assemblies": assemblies,
            "unparsed": unparsed,
            "symbols": symbols,
            "versionStrings": version_strings,
            "warnings": warnings,
        }),
        ManagedScanResult::Il2cpp => {
            json!({ "kind": "il2cpp", "reason": IL2CPP_REASON, "warnings": warnings })
        }
        ManagedScanResult::None => json!({ "kind": "none", "warnings": warnings }),
    })
}

/// `runtime_dlls`: `{ root, extraRoots? }` -> `{ dlls: [{ name, path, isGamelibShim }] }`.
fn runtime_dlls(map: &Map<String, Value>) -> Result<Value, String> {
    let args = Args::new("runtime_dlls", map, &["root", "extraRoots"])?;
    let extra: Vec<PathBuf> = args
        .opt_strings("extraRoots")?
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let dlls: Vec<Value> = find_runtime_loaded_steam_api_dlls(&args.path("root")?, &extra)
        .iter()
        .map(|dll| {
            json!({
                "name": dll.name,
                "path": path_text(&dll.path),
                "isGamelibShim": dll.is_gamelib_shim,
            })
        })
        .collect();
    Ok(json!({ "dlls": dlls }))
}

/// `runtime_lookup`: `{ symbols }` -> `{ runtimeLookup }`: the game resolves interfaces at runtime.
fn runtime_lookup(map: &Map<String, Value>) -> Result<Value, String> {
    let args = Args::new("runtime_lookup", map, &["symbols"])?;
    Ok(json!({ "runtimeLookup": uses_runtime_interface_lookup(&args.strings("symbols")?) }))
}

/// `shim_exports`: `{ arch, symbols? }` -> `{ count, exported }`: how many names the shim of `arch` exports,
/// and which of `symbols` (in the order given) are among them.
fn shim_exports(map: &Map<String, Value>) -> Result<Value, String> {
    let args = Args::new("shim_exports", map, &["arch", "symbols"])?;
    let table = match args.arch("arch")? {
        ScanArch::X86 => SHIM86_EXPORTS,
        ScanArch::X64 => SHIM64_EXPORTS,
    };
    let exported: Vec<String> = args
        .opt_strings("symbols")?
        .into_iter()
        .filter(|symbol| table.contains(&symbol.as_str()))
        .collect();
    Ok(json!({ "count": table.len(), "exported": exported }))
}

/// `unreal_layout`: `{ bottleDir, dir }` -> `{ steamworksDir, shippingExes }`, or `null` when no real
/// `Engine/` folder sits beside the stub.
fn unreal_layout(map: &Map<String, Value>) -> Result<Value, String> {
    let args = Args::new("unreal_layout", map, &["bottleDir", "dir"])?;
    Ok(
        match find_unreal_layout(&args.path("bottleDir")?, &args.path("dir")?) {
            None => Value::Null,
            Some(layout) => json!({
                "steamworksDir": layout.steamworks_dir.as_deref().map(path_text),
                "shippingExes": layout
                    .shipping_exes
                    .iter()
                    .map(|exe| path_text(exe))
                    .collect::<Vec<_>>(),
            }),
        },
    )
}

/// `verdict_parse`: the one `{ record }` member, any JSON value; every other member is refused.
fn verdict_parse(map: &Map<String, Value>) -> Result<Value, String> {
    let bad = || "verdict_parse:bad-args".to_string();
    let record = match (map.len(), map.get("record")) {
        (1, Some(record)) => record,
        _ => return Err(bad()),
    };
    match parse_bridge_verdict(record) {
        Some(verdict) => serde_json::to_value(&verdict).map_err(|_| bad()),
        None => Ok(Value::Null),
    }
}

/// `walk_root`: `{ bottleDir, exePath, installPath? }` -> `{ root }`: the bottle-contained root the walks use.
fn walk_root(map: &Map<String, Value>) -> Result<Value, String> {
    let args = Args::new("walk_root", map, &["bottleDir", "exePath", "installPath"])?;
    let install = args.opt_string("installPath")?.map(Path::new);
    let root = resolve_walk_root(&args.path("bottleDir")?, &args.path("exePath")?, install);
    Ok(json!({ "root": path_text(&root) }))
}

/// Runs `op` over its one argument value.
fn run(op: &str, arg: &Value) -> Result<Value, String> {
    if !CLI_OPS.contains(&op) {
        return Err(format!("{op}:unknown-op"));
    }
    let Value::Object(args) = arg else {
        return Err(format!("{op}:bad-args"));
    };
    match op {
        "coverage_evaluate" => coverage_evaluate(args),
        "drm_evidence" => drm_evidence(args),
        "effective_arch" => effective_arch(args),
        "importer_pes" => importer_pes(args),
        "interface_versions" => interface_versions(args),
        "managed_partition" => managed_partition(args),
        "managed_scan" => managed_scan(args),
        "runtime_dlls" => runtime_dlls(args),
        "runtime_lookup" => runtime_lookup(args),
        "shim_exports" => shim_exports(args),
        "unreal_layout" => unreal_layout(args),
        "verdict_parse" => verdict_parse(args),
        "walk_root" => walk_root(args),
        _ => Err(format!("{op}:unknown-op")),
    }
}

fn usage() -> ! {
    eprintln!("{USAGE}");
    exit(64)
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match argv.as_slice() {
        [flag] if flag == "--list" => {
            let mut ops = CLI_OPS.to_vec();
            ops.sort_unstable();
            println!("{}", serde_json::to_string(&ops).unwrap_or_default());
        }
        [op, json_arg] if !op.starts_with("--") => {
            let Ok(value) = serde_json::from_str::<Value>(json_arg) else {
                usage()
            };
            match run(op, &value) {
                Ok(result) => println!("{}", serde_json::to_string(&result).unwrap_or_default()),
                Err(error) => {
                    eprintln!("{error}");
                    exit(2)
                }
            }
        }
        _ => usage(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_op_list_is_sorted() {
        let mut sorted = CLI_OPS.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, CLI_OPS);
    }

    #[test]
    fn run_refuses_an_unknown_op_and_a_non_object() {
        assert_eq!(run("nope", &json!({})), Err("nope:unknown-op".to_string()));
        for op in CLI_OPS {
            assert_eq!(
                run(op, &json!([])),
                Err(format!("{op}:bad-args")),
                "{op} takes an object"
            );
        }
    }

    #[test]
    fn every_listed_op_has_a_handler() {
        for op in CLI_OPS {
            // An empty object is never a valid argument, so a handler answers bad-args, never unknown-op.
            assert_eq!(run(op, &json!({})), Err(format!("{op}:bad-args")), "{op}");
        }
    }
}
