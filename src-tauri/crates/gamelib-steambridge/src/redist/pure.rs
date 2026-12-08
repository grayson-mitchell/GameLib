//! The pure helpers of the shared-redist runner (`bridge/sharedRedists.ts`, 95.1-06, SC1): the argv builders, the
//! `reg` output parsers, the ledger key and the exit-code rule. No I/O, no ports.
//!
//! Each helper is a line-for-line twin of the TypeScript one and is held to the `redist_pure` goldens, every
//! vector of which replays through `tests/golden_redist_pure.rs`. The three helpers that already had twins in
//! `gamelib-steaminstall` (`classifySharedRedist`, `declaredSharedRedistDepotIds`, `readInstallScript`) and the
//! cmd.exe metacharacter test (`hasCmdMetachar`) are reused from there, never copied.
//!
//! The security rule (T-95.1-09). An installscript is Valve content from a CDN, and its strings become an argv
//! run inside a bottle, so [`build_redist_process_command_parts`] answers `None` for anything the TypeScript
//! refused: a control character, a path that escapes `<installDir>\_CommonRedist\`, a `..` segment, a quote, a
//! cmd.exe metacharacter in a `.cmd` path or argument, or an argument that is not a switch for an auto kind. It
//! builds an argv array and never a shell string.
//!
//! JS string semantics are kept where a vector shows them: `\s` and `trim()` fold the JS whitespace set (which
//! holds U+FEFF and not U+0085), a `/i` match folds ASCII only, and `\d` is `[0-9]`.
//!
//! Secret hygiene (T-28-04): [`PureError`] names a reason; a caller logs [`PureError::reason`], never the path.

use std::fmt;

use gamelib_steaminstall::redist::{
    has_cmd_metachar, InstallScriptEntry, InstallScriptProcess, SharedRedistKind,
};
use serde_json::Value;

/// The Windows version a bridge bottle reports, for `Requirement_OS { OSType }` checks (RESEARCH A6, assumed).
/// Only the opt-in .NET path ever meets an OSType requirement.
pub const BOTTLE_WINDOWS_VERSION: &str = "Windows 10";

/// Wine's per-user driver selection key (the `Graphics` value picks the display driver).
const WINE_DRIVERS_KEY: &str = "HKEY_CURRENT_USER\\Software\\Wine\\Drivers";

/// What a helper that throws in the TypeScript answers here. [`fmt::Display`] is the TypeScript message, which
/// is what the goldens recorded; a log line carries [`PureError::reason`] only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PureError {
    /// A registry key, value name or driver name holding `"`, CR, LF or NUL. The label is the TS one
    /// (`HasRunKey`, `entry name`, `Graphics driver`).
    ForbiddenChar(&'static str),
    /// A host path that does not start with `/`. Carries the path as the TypeScript message does.
    NotAbsolute(String),
    /// A host path holding CR, LF or NUL.
    ControlChar,
}

impl PureError {
    /// A fixed word naming the failure, safe to log.
    pub fn reason(&self) -> &'static str {
        match self {
            PureError::ForbiddenChar(_) => "forbidden_char",
            PureError::NotAbsolute(_) => "not_absolute",
            PureError::ControlChar => "control_char",
        }
    }
}

impl fmt::Display for PureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PureError::ForbiddenChar(label) => write!(f, "{label} contains a forbidden character"),
            PureError::NotAbsolute(p) => write!(f, "expected an absolute host path, got: {p}"),
            PureError::ControlChar => f.write_str("host path contains a control character"),
        }
    }
}

impl std::error::Error for PureError {}

// ---------------------------------------------------------------------------------------------
// JS string semantics
// ---------------------------------------------------------------------------------------------

/// A JS `\s` character, which is what `String.prototype.trim` strips too.
fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'
            | '\u{000A}'
            | '\u{000B}'
            | '\u{000C}'
            | '\u{000D}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// `s.trim()`.
fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_space)
}

/// `CONTROL_CHARS` (`/[\r\n\0]/`).
fn has_control_char(s: &str) -> bool {
    s.contains(['\r', '\n', '\0'])
}

/// `FORBIDDEN_CHARS` (`/["\r\n\0]/`).
fn has_forbidden_char(s: &str) -> bool {
    s.contains(['"', '\r', '\n', '\0'])
}

/// `hasDotDotSegment`: a `..` segment on either separator.
fn has_dot_dot_segment(p: &str) -> bool {
    p.split(['\\', '/']).any(|seg| seg == "..")
}

/// A `/%INSTALLDIR%/i` test (the `i` flag folds ASCII only).
fn mentions_installdir(s: &str) -> bool {
    s.to_ascii_lowercase().contains("%installdir%")
}

/// `s.replace(/%INSTALLDIR%/gi, with)` with `with` taken literally. The TS passes the directory as a
/// replacement string, where `$&`, `$1`, `` $` `` and `$'` are patterns, so an install dir holding a `$` was
/// mangled there; the directory is data, and a literal replacement is the fix.
fn replace_installdir(s: &str, with: &str) -> String {
    const NEEDLE: &str = "%installdir%";
    let lower = s.to_ascii_lowercase();
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    while let Some(found) = lower[at..].find(NEEDLE) {
        let start = at + found;
        out.push_str(&s[at..start]);
        out.push_str(with);
        at = start + NEEDLE.len();
    }
    out.push_str(&s[at..]);
    out
}

// ---------------------------------------------------------------------------------------------
// Paths and the process command line
// ---------------------------------------------------------------------------------------------

/// `entryAppliesToBottle`: does this entry's Requirement_OS apply to a GameLib bridge bottle? Bridge bottles
/// are win64 (measured), so `Is64BitWindows 1` holds. OSType applies only when it equals the bottle's reported
/// Windows version.
pub fn entry_applies_to_bottle(entry: &InstallScriptEntry) -> bool {
    let Some(req) = &entry.requirement_os else {
        return true;
    };
    if req
        .is64_bit_windows
        .as_deref()
        .is_some_and(|v| js_trim(v) == "0")
    {
        return false;
    }
    if req
        .os_type
        .as_deref()
        .is_some_and(|v| js_trim(v).to_lowercase() != BOTTLE_WINDOWS_VERSION.to_lowercase())
    {
        return false;
    }
    true
}

/// `toBottleWindowsPath`: a host path as the Windows path a bottle sees. Every bridge bottle maps `z:` to `/`
/// (measured).
pub fn to_bottle_windows_path(host_path: &str) -> Result<String, PureError> {
    if !host_path.starts_with('/') {
        return Err(PureError::NotAbsolute(host_path.to_string()));
    }
    if has_control_char(host_path) {
        return Err(PureError::ControlChar);
    }
    Ok(format!("Z:{}", host_path.replace('/', "\\")))
}

/// `splitWindowsCommand`: the quote-aware Windows command-line splitter. Double quotes group and are removed.
fn split_windows_command(command: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut has = false;
    for ch in command.chars() {
        if ch == '"' {
            in_quotes = !in_quotes;
            has = true;
        } else if is_js_space(ch) && !in_quotes {
            if has {
                tokens.push(std::mem::take(&mut cur));
            }
            cur.clear();
            has = false;
        } else {
            cur.push(ch);
            has = true;
        }
    }
    if has {
        tokens.push(cur);
    }
    tokens
}

/// `SWITCH_TOKEN_RE` (`/^\/[A-Za-z0-9:]+$/`).
fn is_switch_token(t: &str) -> bool {
    match t.strip_prefix('/') {
        Some(rest) => {
            !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b':')
        }
        None => false,
    }
}

/// `buildRedistProcessCommandParts`: the argv that runs one installscript process inside the bottle, or `None`
/// when the entry does not satisfy the containment rules (T-rkj-02, T-95.1-09). An argv array only, never a
/// shell string.
///
/// Auto kinds (vcredist/directx) accept switch-only arguments. Kind `other` (trusted opt-in) additionally
/// accepts a bare `msiexec` and quoted arguments; any token that referenced `%INSTALLDIR%` must still resolve
/// under `<installDirWin>\_CommonRedist\`.
///
/// A `.cmd` process runs through `cmd /c`, which re-parses its command line, so for `.cmd` the expanded path
/// and every argument must be free of cmd metacharacters (`has_cmd_metachar`). The install dir is held to the
/// same rule for every kind, and no process path may hold a quote.
pub fn build_redist_process_command_parts(
    proc: &InstallScriptProcess,
    kind: SharedRedistKind,
    install_dir_win: &str,
) -> Option<Vec<String>> {
    let command = proc.command.as_deref().unwrap_or("");
    if has_control_char(&proc.process) || has_control_char(command) {
        return None;
    }
    if has_control_char(install_dir_win) || has_cmd_metachar(install_dir_win) {
        return None;
    }
    let dir = install_dir_win.trim_end_matches('\\');
    let prefix = format!("{dir}\\_CommonRedist\\").to_lowercase();
    let expand = |s: &str| replace_installdir(s, dir);
    let contained = |expanded: &str| {
        expanded.to_lowercase().starts_with(&prefix) && !has_dot_dot_segment(expanded)
    };

    let raw_proc = js_trim(&proc.process);
    let is_msiexec = kind == SharedRedistKind::Other && raw_proc.to_lowercase() == "msiexec";
    let proc_path = if is_msiexec {
        "msiexec".to_string()
    } else {
        expand(raw_proc)
    };
    if !is_msiexec && !contained(&proc_path) {
        return None;
    }
    if proc_path.contains('"') {
        return None;
    }
    let lower_proc = proc_path.to_lowercase();
    if !is_msiexec && !(lower_proc.ends_with(".exe") || lower_proc.ends_with(".cmd")) {
        return None;
    }

    let args: Vec<String> = if kind == SharedRedistKind::Other {
        let mut args = Vec::new();
        for raw in split_windows_command(command) {
            let expanded = expand(&raw);
            if mentions_installdir(&raw) && !contained(&expanded) {
                return None;
            }
            args.push(expanded);
        }
        args
    } else {
        let args: Vec<String> = command
            .split(is_js_space)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .collect();
        if !args.iter().all(|t| is_switch_token(t)) {
            return None;
        }
        args
    };

    if is_msiexec {
        let mut argv = vec!["msiexec".to_string()];
        argv.extend(args);
        return Some(argv);
    }
    if lower_proc.ends_with(".cmd") {
        if has_cmd_metachar(&proc_path) || args.iter().any(|a| has_cmd_metachar(a)) {
            return None;
        }
        let mut argv = vec!["cmd".to_string(), "/c".to_string(), proc_path];
        argv.extend(args);
        return Some(argv);
    }
    let mut argv = vec![proc_path];
    argv.extend(args);
    Some(argv)
}

// ---------------------------------------------------------------------------------------------
// The registry argv and its output
// ---------------------------------------------------------------------------------------------

/// `assertSafeRegValue`.
fn assert_safe_reg_value(label: &'static str, value: &str) -> Result<(), PureError> {
    if has_forbidden_char(value) {
        Err(PureError::ForbiddenChar(label))
    } else {
        Ok(())
    }
}

fn strings(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| (*p).to_string()).collect()
}

/// `buildHasRunKeyAddParts`: the `reg add` argv that writes Steam's HasRunKey mark (lowercased entry name,
/// 32-bit view).
pub fn build_has_run_key_add_parts(key: &str, name: &str) -> Result<Vec<String>, PureError> {
    assert_safe_reg_value("HasRunKey", key)?;
    assert_safe_reg_value("entry name", name)?;
    Ok(strings(&[
        "reg",
        "add",
        key,
        "/v",
        &name.to_lowercase(),
        "/t",
        "REG_DWORD",
        "/d",
        "1",
        "/reg:32",
        "/f",
    ]))
}

/// `buildHasRunKeyQueryParts`: the `reg query` argv that reads the HasRunKey mark
/// [`build_has_run_key_add_parts`] writes.
pub fn build_has_run_key_query_parts(key: &str, name: &str) -> Result<Vec<String>, PureError> {
    assert_safe_reg_value("HasRunKey", key)?;
    assert_safe_reg_value("entry name", name)?;
    Ok(strings(&[
        "reg",
        "query",
        key,
        "/v",
        &name.to_lowercase(),
        "/reg:32",
    ]))
}

/// `s` with the ASCII-case-insensitive prefix `p` removed (a `/i` match folds ASCII only).
fn strip_prefix_ci<'a>(s: &'a str, p: &str) -> Option<&'a str> {
    let b = s.as_bytes();
    if b.len() >= p.len() && b[..p.len()].eq_ignore_ascii_case(p.as_bytes()) {
        // The first `p.len()` bytes are ASCII, so this is a character boundary.
        Some(&s[p.len()..])
    } else {
        None
    }
}

/// `parseRegQueryDword` (`/REG_DWORD\s+0x([0-9a-f]+)/i`): the DWORD out of `reg query` stdout, the first
/// match; `None` when no REG_DWORD value is present. A value past `u64` saturates (a DWORD is 32 bits; the JS
/// answered a float there).
pub fn parse_reg_query_dword(stdout: &str) -> Option<u64> {
    const TAG: &str = "reg_dword";
    // ASCII lowering keeps every byte offset.
    let lower = stdout.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find(TAG) {
        let at = from + found;
        let rest = &stdout[at + TAG.len()..];
        let after_space = rest.trim_start_matches(is_js_space);
        if after_space.len() < rest.len() {
            if let Some(hex) = strip_prefix_ci(after_space, "0x") {
                let digits: Vec<u8> = hex.bytes().take_while(|b| b.is_ascii_hexdigit()).collect();
                if !digits.is_empty() {
                    return Some(digits.iter().fold(0u64, |acc, b| {
                        let d = u64::from((*b as char).to_digit(16).unwrap_or(0));
                        acc.saturating_mul(16).saturating_add(d)
                    }));
                }
            }
        }
        // `reg_dword` starts with an ASCII byte, so `at + 1` is a boundary.
        from = at + 1;
    }
    None
}

/// `buildWineGraphicsQueryParts`: the `reg query` argv for the Wine display driver choice (Graphics).
pub fn build_wine_graphics_query_parts() -> Vec<String> {
    strings(&["reg", "query", WINE_DRIVERS_KEY, "/v", "Graphics"])
}

/// `buildWineGraphicsSetParts`: the `reg add` argv that sets the Wine display driver (e.g. `null`).
pub fn build_wine_graphics_set_parts(value: &str) -> Result<Vec<String>, PureError> {
    assert_safe_reg_value("Graphics driver", value)?;
    Ok(strings(&[
        "reg",
        "add",
        WINE_DRIVERS_KEY,
        "/v",
        "Graphics",
        "/t",
        "REG_SZ",
        "/d",
        value,
        "/f",
    ]))
}

/// `buildWineGraphicsDeleteParts`: the `reg delete` argv that removes the Graphics value (back to the default
/// driver).
pub fn build_wine_graphics_delete_parts() -> Vec<String> {
    strings(&["reg", "delete", WINE_DRIVERS_KEY, "/v", "Graphics", "/f"])
}

/// A JS line terminator, which is what a `/m` `^` and `$` split on.
fn is_js_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// One attempt of `^[ \t]*Graphics[ \t]+REG_SZ(?:[ \t]+([^\r\n]*))?$` (`/i`) at the start of a line: the
/// trimmed value (empty when the group did not take part), `None` when the line does not match.
fn graphics_at(line: &str) -> Option<String> {
    let rest = line.trim_start_matches([' ', '\t']);
    let rest = strip_prefix_ci(rest, "graphics")?;
    let after_space = rest.trim_start_matches([' ', '\t']);
    if after_space.len() == rest.len() {
        return None;
    }
    let rest = strip_prefix_ci(after_space, "reg_sz")?;
    let value = rest.trim_start_matches([' ', '\t']);
    if value.len() < rest.len() {
        // `[ \t]+` then `[^\r\n]*`, which always reaches a `$` (a CR, an LF or the end).
        let end = value.find(['\r', '\n']).unwrap_or(value.len());
        return Some(js_trim(&value[..end]).to_string());
    }
    // No blank after `REG_SZ`: the optional group is skipped and `$` must hold right here.
    match rest.chars().next() {
        None => Some(String::new()),
        Some(c) if is_js_line_terminator(c) => Some(String::new()),
        Some(_) => None,
    }
}

/// `parseRegQueryGraphics`: the Graphics REG_SZ out of `reg query` stdout; `""` for an empty value, `None`
/// when absent. The first matching line wins.
pub fn parse_reg_query_graphics(stdout: &str) -> Option<String> {
    let mut starts = vec![0];
    for (i, c) in stdout.char_indices() {
        if is_js_line_terminator(c) {
            starts.push(i + c.len_utf8());
        }
    }
    starts
        .into_iter()
        .find_map(|start| graphics_at(&stdout[start..]))
}

// ---------------------------------------------------------------------------------------------
// Exit codes, the opt-in, the ledger key and Wine Mono
// ---------------------------------------------------------------------------------------------

/// `isRedistSuccessExit`: Steam accepts only exit code 0. Treating 3010 (reboot required) and 1638 (newer
/// version present) as done for `vcredist` is a deliberate, recorded deviation from Steam (RESEARCH Q5.6, A4):
/// direct 2005-2013 exes return them, and Steam would re-run those on every launch.
pub fn is_redist_success_exit(kind: SharedRedistKind, code: Option<i64>) -> bool {
    if code == Some(0) {
        return true;
    }
    kind == SharedRedistKind::Vcredist && matches!(code, Some(3010 | 1638))
}

/// `normaliseSharedRedistOptIn`: the opt-in ids from a known-fixes profile, numeric strings only (`\d` is
/// `[0-9]`), deduped, in order. Anything but a list is empty.
pub fn normalise_shared_redist_opt_in(value: &Value) -> Vec<String> {
    let Some(list) = value.as_array() else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for v in list {
        if let Some(id) = v.as_str() {
            if !id.is_empty()
                && id.bytes().all(|b| b.is_ascii_digit())
                && !out.iter().any(|o| o == id)
            {
                out.push(id.to_string());
            }
        }
    }
    out
}

/// `encodeKeyPart`: lowercased, `%` and `|` percent-encoded.
fn encode_key_part(s: &str) -> String {
    s.to_lowercase().replace('%', "%25").replace('|', "%7C")
}

/// `sharedRedistLedgerKey`: the ledger key for one installscript entry (IN-02). With a HasRunKey it is
/// `<key>|<name>`, both lowercased, so it matches Steam's own (key, value) identity across depots. Without
/// one it is `|<depotId>|<name>`, so two such entries with the same name in different depots stay distinct.
/// `%` and `|` inside a part are percent-encoded, so a part can never forge a separator and the two shapes
/// (one `|` and two) can never collide.
pub fn shared_redist_ledger_key(has_run_key: Option<&str>, name: &str, depot_id: &str) -> String {
    match has_run_key {
        None => format!("|{}|{}", encode_key_part(depot_id), encode_key_part(name)),
        Some(key) => format!("{}|{}", encode_key_part(key), encode_key_part(name)),
    }
}

/// `buildMonoSupportMsiParts` (59-32 H1): the argv that registers an engine's bundled Wine Mono "support"
/// package in a bottle whose creation skipped it (DXSETUP's Managed DirectX step needs a registered runtime).
/// The path is a unix path the caller found inside the engine's own tree; it is mapped to the Z: drive.
/// `None` for a path that is not absolute or carries a quote or control character.
pub fn build_mono_support_msi_parts(msi_unix_path: &str) -> Option<Vec<String>> {
    if !msi_unix_path.starts_with('/') {
        return None;
    }
    if has_control_char(msi_unix_path) || msi_unix_path.contains('"') {
        return None;
    }
    Some(vec![
        "msiexec".to_string(),
        "/i".to_string(),
        format!("Z:{}", msi_unix_path.replace('/', "\\")),
    ])
}

/// `systemRegHasWineMono` (59-32 H1): whether a wine system.reg dump shows a registered Wine Mono.
pub fn system_reg_has_wine_mono(system_reg: &str) -> bool {
    system_reg.to_ascii_lowercase().contains("wine-mono")
}
