//! The files family's pure logic (Phase 98, 98-08): the path containment, the folder-open classification and the disk-space reply
//! the Node sidecar's `shellFilesFlowRegistration.ts` computed, ported as pure functions and pinned to goldens recorded from the real
//! TypeScript under `tests/fixtures/golden/files/`.
//!
//! No clock, no environment read, no process spawn: the shell hands in the roots, the probe results and the platform facts, so every
//! rule here replays under a unit test on any host.
//!
//! - [`contained_path`]: `assertContainedPath` (the renderer's app name must stay inside `GamesConfig`).
//! - [`is_launchable_bundle`] and [`classify_folder_target`]: `isLaunchableBundle` and `classifyFolderTarget` (open a real directory,
//!   reveal anything else, refuse a malformed one).
//! - [`parse_df`], [`parse_logical_disk`] and [`disk_space_reply`]: the disk probe's parsing and the `checkDiskSpace` reply.
//!
//! A refusal names a category and never the renderer's text (T-98-22).

use serde_json::{json, Value};

/// Which operating system's path rules a function applies. The shell passes the running platform; the goldens cover both, whatever
/// host the replay runs on, so a Windows path is right on any machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavour {
    /// `/` separators, case-sensitive.
    Posix,
    /// `/` and `\` separators, drive letters and UNC roots, case-insensitive.
    Win32,
}

impl Flavour {
    /// The flavour a golden names (`"posix"` or `"win32"`).
    pub fn from_name(name: &str) -> Option<Flavour> {
        match name {
            "posix" => Some(Flavour::Posix),
            "win32" => Some(Flavour::Win32),
            _ => None,
        }
    }
}

/// Why a renderer-supplied path was refused: a category the shell logs, never the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// A name that resolves outside its root.
    Escapes,
    /// A path that is not a plausible absolute path (a NUL, empty, relative, `..` segment, URL or UNC shape).
    Shape,
    /// A path that does not exist.
    Missing,
}

impl Refusal {
    /// The fixed word the shell's log line carries.
    pub fn kind(self) -> &'static str {
        match self {
            Refusal::Escapes => "escapes",
            Refusal::Shape => "shape",
            Refusal::Missing => "missing",
        }
    }
}

/// Appends the segments of `rest` to `out` the way Node's `normalizeString` does for an absolute path: `.` and empty segments are
/// dropped and `..` removes the last one (and is dropped at the root).
fn push_segments(out: &mut Vec<String>, rest: &str, is_sep: fn(char) -> bool) {
    for segment in rest.split(is_sep) {
        match segment {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            other => out.push(other.to_string()),
        }
    }
}

fn is_posix_sep(c: char) -> bool {
    c == '/'
}

fn is_win_sep(c: char) -> bool {
    c == '/' || c == '\\'
}

/// `assertContainedPath(root, candidate)`: the path `candidate` names under `root`, or [`Refusal::Escapes`] when it resolves outside
/// it. Backslashes become `/` first (an un-normalised `..\..\evil` would resolve as one opaque segment on a posix host). `root` is an
/// absolute path of the given flavour. The result is the resolved path as a string in that flavour, so a Windows path is right on any
/// host; the caller acts on this value, never on the candidate.
pub fn contained_path(root: &str, candidate: &str, flavour: Flavour) -> Result<String, Refusal> {
    let candidate = candidate.replace('\\', "/");
    match flavour {
        Flavour::Posix => contained_posix(root, &candidate),
        Flavour::Win32 => contained_win32(root, &candidate),
    }
}

fn contained_posix(root: &str, candidate: &str) -> Result<String, Refusal> {
    let mut root_segments = Vec::new();
    push_segments(&mut root_segments, root, is_posix_sep);
    let mut dest = Vec::new();
    if !candidate.starts_with('/') {
        dest.clone_from(&root_segments);
    }
    push_segments(&mut dest, candidate, is_posix_sep);
    if !dest.starts_with(&root_segments) {
        return Err(Refusal::Escapes);
    }
    Ok(format!("/{}", dest.join("/")))
}

/// One Windows path split the way Node's `win32.resolve` reads it: the device (`C:` or `\\server\share`, or empty), whether it is
/// rooted, and the rest after the root.
struct WinParts<'a> {
    device: String,
    absolute: bool,
    rest: &'a str,
}

fn parse_win32(path: &str) -> WinParts<'_> {
    let bytes = path.as_bytes();
    let len = bytes.len();
    let sep = |i: usize| bytes[i] == b'/' || bytes[i] == b'\\';
    let mut device = String::new();
    let mut absolute = false;
    let mut root_end = 0;
    if len == 1 {
        if sep(0) {
            root_end = 1;
            absolute = true;
        }
    } else if len > 1 && sep(0) {
        absolute = true;
        if sep(1) {
            // A double separator: a UNC root needs a server and a share.
            let mut j = 2;
            let mut last = j;
            while j < len && !sep(j) {
                j += 1;
            }
            if j < len && j != last {
                let server = &path[last..j];
                last = j;
                while j < len && sep(j) {
                    j += 1;
                }
                if j < len && j != last {
                    last = j;
                    while j < len && !sep(j) {
                        j += 1;
                    }
                    if j == len || j != last {
                        device = format!("\\\\{server}\\{}", &path[last..j]);
                        root_end = j;
                    }
                }
            }
        } else {
            root_end = 1;
        }
    } else if len > 1 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        device = path[..2].to_string();
        root_end = 2;
        if len > 2 && sep(2) {
            absolute = true;
            root_end = 3;
        }
    }
    WinParts {
        device,
        absolute,
        rest: &path[root_end..],
    }
}

fn contained_win32(root: &str, candidate: &str) -> Result<String, Refusal> {
    let root_parts = parse_win32(root);
    let cand = parse_win32(candidate);
    let mut dest: Vec<String> = Vec::new();
    let device = if !cand.device.is_empty() {
        if !cand.absolute {
            // A drive-relative name (`C:name`) joins the root only on the root's own drive; on another drive it resolves against that
            // drive's working directory, which is outside the root.
            if !cand.device.eq_ignore_ascii_case(&root_parts.device) {
                return Err(Refusal::Escapes);
            }
            push_segments(&mut dest, root_parts.rest, is_win_sep);
        }
        cand.device.clone()
    } else {
        if !cand.absolute {
            push_segments(&mut dest, root_parts.rest, is_win_sep);
        }
        root_parts.device.clone()
    };
    push_segments(&mut dest, cand.rest, is_win_sep);
    if !device.eq_ignore_ascii_case(&root_parts.device) {
        return Err(Refusal::Escapes);
    }
    let mut root_segments = Vec::new();
    push_segments(&mut root_segments, root_parts.rest, is_win_sep);
    let inside = dest.len() >= root_segments.len()
        && root_segments
            .iter()
            .zip(&dest)
            .all(|(a, b)| a.to_lowercase() == b.to_lowercase());
    if !inside {
        return Err(Refusal::Escapes);
    }
    Ok(format!("{device}\\{}", dest.join("\\")))
}

/// The goldens' reply for a refused or accepted containment case: `{ "ok": path }` or `{ "refused": kind }`.
pub fn containment_reply(result: &Result<String, Refusal>) -> Value {
    match result {
        Ok(path) => json!({ "ok": path }),
        Err(refusal) => json!({ "refused": refusal.kind() }),
    }
}

/// The extensions of the directories the OS treats as launchable or installable bundles: revealed, never opened. The shell's own
/// `shell_open.rs` list is held equal to this one by a test in the shell, so the two cannot drift.
pub const BUNDLE_EXTENSIONS: &[&str] = &[
    "app",
    "prefpane",
    "saver",
    "workflow",
    "action",
    "plugin",
    "bundle",
    "framework",
    "component",
    "kext",
    "mdimporter",
    "qlgenerator",
    "xpc",
    "appex",
    "wdgt",
    "pkg",
    "mpkg",
];

/// `isLaunchableBundle`: true when the last path segment (trailing separators dropped, either separator) has an extension, past a
/// leading dot, that names a launchable bundle (ASCII case-insensitive).
pub fn is_launchable_bundle(path: &str) -> bool {
    let trimmed = path.trim_end_matches(['/', '\\']);
    let base = trimmed.rsplit(['/', '\\']).next().unwrap_or("");
    let Some(dot) = base.rfind('.') else {
        return false;
    };
    if dot == 0 {
        return false;
    }
    let extension = base[dot + 1..].to_lowercase();
    BUNDLE_EXTENSIONS.contains(&extension.as_str())
}

/// What the shell does with a renderer-supplied folder target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderMode {
    /// An existing directory that is not a launchable bundle: the OS opens it.
    Open,
    /// Any other existing path (a file, an executable, a bundle): the OS file manager reveals it, never runs it.
    Reveal,
}

/// The filesystem facts `classify_folder_target` needs, injected so the decision replays without a disk.
pub trait FolderProbe {
    /// The real path of `path` and whether it is a directory, or `None` when it cannot be resolved or read.
    fn resolve_dir(&self, path: &str) -> Option<(String, bool)>;
}

/// `isAbsolute` of the flavour, after backslashes became `/`: a leading `/`, or on Windows a drive letter, `:` and a separator.
fn is_absolute_normalised(normalised: &str, flavour: Flavour) -> bool {
    if normalised.starts_with('/') {
        return true;
    }
    let bytes = normalised.as_bytes();
    flavour == Flavour::Win32
        && bytes.len() > 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && bytes[2] == b'/'
}

/// `assertPlausibleAbsolutePath` plus the URL and UNC checks of `classifyFolderTarget`: no NUL, not blank, absolute once backslashes
/// are slashes, no `..` segment, and no `://` anywhere or `\\` or `//` prefix.
fn plausible_folder_shape(path: &str, flavour: Flavour) -> bool {
    if path.contains('\0') || path.trim().is_empty() {
        return false;
    }
    let normalised = path.replace('\\', "/");
    if !is_absolute_normalised(&normalised, flavour) {
        return false;
    }
    if normalised.split('/').any(|segment| segment == "..") {
        return false;
    }
    !(path.contains("://") || path.starts_with("\\\\") || path.starts_with("//"))
}

/// `classifyFolderTarget`: a malformed shape is [`Refusal::Shape`], a path the probe cannot resolve is [`Refusal::Missing`], an existing
/// directory that is not a launchable bundle is [`FolderMode::Open`] and anything else existing is [`FolderMode::Reveal`]. The bundle
/// test runs on the REAL path, so a symlink to a bundle is revealed.
pub fn classify_folder_target(
    path: &str,
    flavour: Flavour,
    probe: &dyn FolderProbe,
) -> Result<FolderMode, Refusal> {
    if !plausible_folder_shape(path, flavour) {
        return Err(Refusal::Shape);
    }
    let Some((real, is_dir)) = probe.resolve_dir(path) else {
        return Err(Refusal::Missing);
    };
    if is_dir && !is_launchable_bundle(&real) {
        Ok(FolderMode::Open)
    } else {
        Ok(FolderMode::Reveal)
    }
}

/// The goldens' reply for a classification: `"open"`, `"reveal"` or the refusal's category.
pub fn classification_reply(result: &Result<FolderMode, Refusal>) -> Value {
    match result {
        Ok(FolderMode::Open) => json!("open"),
        Ok(FolderMode::Reveal) => json!("reveal"),
        Err(refusal) => json!(refusal.kind()),
    }
}
