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

/// The Windows version a bridge bottle reports, for `Requirement_OS { OSType }` checks (RESEARCH A6, assumed).
/// Only the opt-in .NET path ever meets an OSType requirement.
pub const BOTTLE_WINDOWS_VERSION: &str = "Windows 10";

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
