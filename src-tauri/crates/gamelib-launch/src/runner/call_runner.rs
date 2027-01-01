//! `callRunner`'s helper path (88.2-07, D-02, D-21): one store CLI command (legendary, gogdl, nile, comet,
//! a sideload script) run as a `SpawnClass::Helper` through the context's spawn seam, with no timeout, the
//! merged environment replacing the inherited one, the credential-free command line logged, every chunk
//! handed to the caller's log writers and to an observer, and a result built from the last `WINDOW_BYTES` of each
//! stream as the child wrote it (read boundaries do not show, and each stream is trimmed once, so a token a pipe cut
//! in two reads stays whole).
//!
//! A port of `callRunner` in `commandRunner.ts`; the differences are in `golden/runner/deltas.json`.
//!
//! - **Dedup (SC2).** Two identical joinable calls in flight share one spawn and one result. A call that
//!   observes the stream neither joins nor registers (49-REVIEW WR-01).
//! - **Abort.** A run registers an abort token under its abort id; [`run_abort`] cancels it and the run
//!   ends as `{ abort: true }`. A tracked kill (`TrackedRegistry::kill_tracked`) and the app shutdown end a run the same
//!   way.
//! - **Logs.** The `Running command` line goes to the general log and to each of the caller's writers,
//!   with `Game Output:` when an app name is found; every chunk then goes to each writer. The writers
//!   (and the result's `fullCommand`) get [`get_runner_call_without_credentials`]'s output. The general
//!   log (`gamelib.log`, which is uploadable) gets the general-log form instead: the runner and deep
//!   absolute arguments by file name, the env as names only (`general_log_command`, quick 261127-u6h). A
//!   game-class run (a launch) gets the launch form: the runner by file name, `args=<redacted N>` and the env
//!   names, no argument text at all (`launch_log_command`, quick 261129-21r and its todo). Each line a run writes
//!   to the general log about itself also goes to [`OutputSink::log_line`], with one more for a clean end, which
//!   the runner log of a store CLI is built from ([`super::runner_log`], quick 261229-c3i).

use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use gamelib_core::process::{ChunkSink, Pipe, ProcSpec};
use gamelib_engine::ctx::Platform;
use gamelib_log::{Entry, Level, Prefix};
use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use super::error_handler::HandlerVerdict;
use super::redact::{
    changed_env_names, file_name_of, get_runner_call_without_credentials, quote_if_necessary,
    redact_parts, reduce_in_text, reduce_part_in_home,
};
use super::sanitize::{LogSanitizer, SanitizedStream};
use super::stream::{ByteWindow, LaunchLogSink, LogHandOff, LogTargets, OutputSink};
use super::{lock, Flight, Registered, RunnerEvent, RunnerName, RunnerTables};
use crate::ctx::LaunchCtx;
use crate::game::capture;
use crate::game::console::{needs_console, CONSOLE_CLOSED_EXIT};
use crate::game::end::{self, Ended, GameEnd};
use crate::game::record;
use crate::game::registry::{GameGuard, RunIds};
use crate::game::spawn::GameSpawn;

/// The label every runner child is registered under (shown when one needs the hard kill).
pub const RUNNER_LABEL: &str = "runner-call";

/// One pipe read of a runner child takes up to this much, as Node's pipes hand over (Pitfall 6).
pub const RUNNER_READ_CHUNK: usize = 64 * 1024;

/// The runner being run: its name, executable, directory and the prefix its general log lines carry.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunnerProps {
    pub name: RunnerName,
    pub bin: String,
    #[serde(default)]
    pub dir: Option<String>,
    /// The TS log prefix value (`Legendary`, `Gog`, `Nile`, `Sideload`, `Steam`).
    pub log_prefix: String,
}

/// Which spawn class a call asks for: a store CLI is a helper (tied to GameLib's life), a game is the user's
/// process and outlives GameLib (88.2-10).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpawnClassArg {
    #[default]
    Helper,
    Game,
}

/// Environment variables in the caller's own order (the order the logged command line lists them in).
/// Accepts a JSON object or a list of `[key, value]` pairs; only a list read from the wire as text keeps
/// an object's order, so the sidecar sends pairs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnvList(pub Vec<(String, String)>);

impl<'de> Deserialize<'de> for EnvList {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<EnvList, D::Error> {
        struct EnvVisitor;
        impl<'de> Visitor<'de> for EnvVisitor {
            type Value = EnvList;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object of strings or a list of [key, value] pairs")
            }

            fn visit_unit<E: de::Error>(self) -> Result<EnvList, E> {
                Ok(EnvList::default())
            }

            fn visit_none<E: de::Error>(self) -> Result<EnvList, E> {
                Ok(EnvList::default())
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<EnvList, A::Error> {
                let mut out = Vec::new();
                while let Some((key, value)) = map.next_entry::<String, String>()? {
                    out.push((key, value));
                }
                Ok(EnvList(out))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<EnvList, A::Error> {
                let mut out = Vec::new();
                while let Some((key, value)) = seq.next_element::<(String, String)>()? {
                    out.push((key, value));
                }
                Ok(EnvList(out))
            }
        }
        deserializer.deserialize_any(EnvVisitor)
    }
}

/// The arguments of one runner call (`launch_runner_call`'s first argument).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunnerCallArgs {
    /// The id `TrackedRegistry::kill_stream` cancels this run by.
    #[serde(default)]
    pub stream_id: String,
    pub command_parts: Vec<String>,
    pub runner: RunnerProps,
    /// What the caller adds to the process environment (the logged line lists only what differs).
    #[serde(default)]
    pub env: EnvList,
    /// Accepted for the game path (88.2-10); the helper path ignores it, as the TS `callRunner` does.
    #[serde(default)]
    pub wrappers: Vec<String>,
    /// The first word of the `Running command:` line; `Running command` when absent.
    #[serde(default)]
    pub log_message_prefix: Option<String>,
    /// The caller's log writers. The runner's own log is not one of them: legendary's and nile's get the run's own
    /// lines through [`OutputSink::log_line`] ([`super::runner_log`]), never a chunk.
    #[serde(default)]
    pub log_targets: Vec<LogHandOff>,
    /// The named sanitizer the text written to the log writers goes through (the TS `logSanitizer`);
    /// the observer and the result window always get the raw chunk.
    #[serde(default)]
    pub log_sanitizer: Option<LogSanitizer>,
    #[serde(default)]
    pub abort_id: Option<String>,
    #[serde(default)]
    pub track_key: Option<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub skip_error_handler: bool,
    /// The caller watches the stream: it neither joins nor registers as joinable.
    #[serde(default)]
    pub observe: bool,
    #[serde(default)]
    pub spawn_class: SpawnClassArg,
    /// The game's own program, when the store CLI of a game run starts it and the caller knows it. Only its header is
    /// read, on Windows, to tell whether the launch keeps its console window ([`needs_console`]).
    #[serde(skip)]
    pub game_program: Option<PathBuf>,
}

/// What the shell knows of its own process and appends to a call: the environment the child inherits
/// (the caller's variables win over it) and the `PATH` the PowerShell probe searches. The crate reads no
/// environment of its own.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerHost {
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub path: String,
}

/// `ExecResult`: what a run answers. A failure carries `error`, an abort carries `abort: true`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecResult {
    pub stdout: String,
    pub stderr: String,
    pub full_command: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub abort: Option<bool>,
}

// ---------------------------------------------------------------------------------------------
// Pieces
// ---------------------------------------------------------------------------------------------

/// Index of the app name within a runner's command parts, per store (`None`: no app name).
fn app_name_index(parts: &[String], runner: RunnerName) -> Option<usize> {
    let find = |words: &[&str]| parts.iter().position(|p| words.contains(&p.as_str()));
    match runner {
        RunnerName::Gog => {
            if let Some(i) = find(&["launch"]) {
                // For GOGdl, between `launch` and the app name there is another element.
                return Some(i + 2);
            }
            find(&["download", "repair", "update"]).map(|i| i + 1)
        }
        // For legendary, the app name comes right after the command.
        RunnerName::Legendary => find(&["launch", "install", "repair", "update"]).map(|i| i + 1),
        // For nile, the app name is the last command part before nile's `--` separator; the known-fix
        // and caller arguments follow it (WR-29).
        RunnerName::Nile => find(&["launch", "install", "update", "verify"]).map(|word| {
            let end = parts[word + 1..]
                .iter()
                .position(|part| part == "--")
                .map_or(parts.len(), |i| word + 1 + i);
            end.saturating_sub(1)
        }),
        RunnerName::Sideload | RunnerName::Steam => None,
    }
}

/// `appNameFromCommandParts`: the app name, or the empty string.
///
/// The name is read from the non-empty parts, the argv the runner spawns: empty parts are skipped because the
/// runner drops them before the spawn, so a trailing empty part no longer names the empty string for nile, and an
/// empty part between the command word and the name no longer hides it (quick 261204-9n9,
/// `app-name-from-filtered-parts` in `golden/runner/deltas.json`).
///
/// For nile the name ends at the first `--` after the command word: the arguments past it are the game's, not
/// the app id (WR-29, `nile-app-name-ends-at-the-separator`).
pub fn app_name_from_command_parts(parts: &[String], runner: RunnerName) -> String {
    let parts: Vec<String> = parts.iter().filter(|p| !p.is_empty()).cloned().collect();
    app_name_index(&parts, runner)
        .and_then(|i| parts.get(i))
        .cloned()
        .unwrap_or_default()
}

/// The capture file is named for the app, or for the tracked key when the command names no app.
fn capture_name_of(app_name: &str, track_key: &str) -> String {
    if app_name.is_empty() {
        track_key.to_string()
    } else {
        app_name.to_string()
    }
}

/// Node's `path.join(dir, bin)` for the plain paths a runner uses: the separator of the platform, empty
/// and `.` segments dropped, `..` resolved against what precedes it.
pub fn join_path(windows: bool, dir: &str, bin: &str) -> String {
    let sep = if windows { '\\' } else { '/' };
    let combined = format!("{dir}{sep}{bin}");
    // A win32 drive (`X:`) is kept whole, as `path.win32.join` keeps it: were it a folder name, `..` would pop it and
    // the answer would be a path on the current drive. A drive with no separator after it stays drive-relative.
    let b = combined.as_bytes();
    let has_drive = windows && b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
    let (drive, rest) = combined.split_at(if has_drive { 2 } else { 0 });
    let absolute = if windows {
        rest.starts_with(['\\', '/'])
    } else {
        rest.starts_with('/')
    };
    let mut kept: Vec<&str> = Vec::new();
    let mut segments = if windows {
        rest.split(['\\', '/']).collect::<Vec<_>>()
    } else {
        rest.split('/').collect::<Vec<_>>()
    };
    // A win32 UNC root (two leading separators, then a server and a share) is kept whole, as `path.win32.join` keeps
    // it: collapsing it to one separator would turn `\\server\share\..` into a path on the current drive. `..` never
    // pops it.
    let mut unc_root: Option<String> = None;
    if windows {
        let is_sep = |i: usize| matches!(b.get(i), Some(b'\\' | b'/'));
        if is_sep(0) && is_sep(1) && b.get(2).is_some() && !is_sep(2) && segments.len() >= 4 {
            // `["", "", server, share, ..]`
            if !segments[3].is_empty() {
                unc_root = Some(format!("\\\\{}\\{}", segments[2], segments[3]));
                segments.drain(..4);
            }
        }
    }
    for segment in segments {
        match segment {
            "" | "." => {}
            ".." => {
                if matches!(kept.last(), Some(last) if *last != "..") {
                    kept.pop();
                } else if !absolute {
                    kept.push("..");
                }
            }
            other => kept.push(other),
        }
    }
    let joined = kept.join(&sep.to_string());
    if let Some(root) = unc_root {
        return if joined.is_empty() {
            root
        } else {
            format!("{root}\\{joined}")
        };
    }
    match (absolute, joined.is_empty()) {
        (true, _) => format!("{drive}{sep}{joined}"),
        (false, true) => format!("{drive}."),
        (false, false) => format!("{drive}{joined}"),
    }
}

/// The program a runner call spawns. With PowerShell it is `powershell`, which runs the runner. On Windows
/// without it (D-47, option a) it is the absolute runner path the funnel resolved, the text the PowerShell form
/// wraps: CreateProcessW does not look for a bare name in `current_dir` (Node's libuv did), and a search by name
/// would let a planted binary win, so the name is never searched for. Elsewhere it is `bin`, with the `./` the
/// caller already put on a name in the runner's folder.
fn program_to_spawn(
    windows: bool,
    use_powershell: bool,
    bin: &str,
    full_runner_path: &str,
) -> String {
    if use_powershell {
        "powershell".to_string()
    } else if windows {
        full_runner_path.to_string()
    } else {
        bin.to_string()
    }
}

/// Whether `powershell` is on `path` (searched with the platform's separator). Only asked on Windows.
fn powershell_on_path(path: &str) -> bool {
    path.split(';').filter(|dir| !dir.is_empty()).any(|dir| {
        [
            "powershell.exe",
            "powershell.cmd",
            "powershell.bat",
            "powershell",
        ]
        .iter()
        .any(|name| {
            std::path::Path::new(dir.trim_matches('"'))
                .join(name)
                .is_file()
        })
    })
}

/// Whether a Windows store helper is started itself, without `powershell Start-Process -Wait`. That form takes about a
/// second longer than the helper does (measured 2026-12-29: 1.23 s against 0.23 s), and the direct start answers the
/// helper's own exit code. PowerShell stays where it does something the direct start does not:
///
/// - a game run: the store's launcher hands off to the game, and `-Wait` also waits for what the program started;
/// - `legendary uninstall`: it runs the game's own uninstaller, and one that goes on in a copy of itself outlives the
///   process legendary waits for. The installs GameLib asks for are `-y`, which starts no prerequisites installer, and
///   gogdl and nile start programs only for `launch`, a game run;
/// - a sideloaded program, which can be anything;
/// - an alternative binary that is not an absolute `.exe` path: `Start-Process` runs a batch file and finds a name.
fn starts_without_powershell(
    runner: RunnerName,
    class: SpawnClassArg,
    parts: &[String],
    full_runner_path: &str,
) -> bool {
    let store_helper = class == SpawnClassArg::Helper
        && match runner {
            RunnerName::Legendary => parts.first().map(String::as_str) != Some("uninstall"),
            RunnerName::Gog | RunnerName::Nile => true,
            _ => false,
        };
    store_helper && is_absolute_windows_exe(full_runner_path)
}

/// Whether `path` is a drive path (`C:\..`) or a UNC path (`\\server\..`) that ends in `.exe`. Read from the text, so the
/// answer is the same on every host.
fn is_absolute_windows_exe(path: &str) -> bool {
    let separator = |byte: Option<&u8>| matches!(byte, Some(b'\\' | b'/'));
    let bytes = path.as_bytes();
    let drive = bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes.get(1) == Some(&b':')
        && separator(bytes.get(2));
    let unc = separator(bytes.first()) && separator(bytes.get(1));
    (drive || unc) && path.to_ascii_lowercase().ends_with(".exe")
}

/// The characters Windows PowerShell 5.1 reads as a single quote inside a single-quoted string: U+0027 and the
/// four typographic quotes U+2018 to U+201B (measured 2026-11-29: `'a<U+2019>b'` fails with "The string is
/// missing the terminator"; U+201C is not special). Each is doubled in a literal.
const POWERSHELL_SINGLE_QUOTES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}'];

/// `value` as a PowerShell single-quoted (verbatim) string: `$name`, `${..}`, `$(..)` and backtick escapes are
/// not evaluated, and every character PowerShell reads as a single quote is doubled so no value can close it. This
/// is the one PowerShell single-quote escaper: the runner's PowerShell form uses it, and so does `gamelib-gog`'s
/// Windows elevation.
pub fn powershell_literal(value: &str) -> String {
    let mut literal = String::with_capacity(value.len() + 2);
    literal.push('\'');
    for c in value.chars() {
        literal.push(c);
        if POWERSHELL_SINGLE_QUOTES.contains(&c) {
            literal.push(c);
        }
    }
    literal.push('\'');
    literal
}

/// One argument quoted by the CommandLineToArgvW rules, always wrapped in double quotes: each `"` is
/// backslash-escaped, the backslashes before a `"` are doubled (n become 2n + 1 before the `"`), and the
/// backslashes before the closing quote are doubled (n become 2n). This follows `toWindowsArgument`
/// (`src/backend/utils/powershellLiteral.ts`) and libuv's quote_cmd_arg, with one difference: both of
/// those wrap only an argument that needs it, this always wraps. Why: a part holding no backslash and no `"` keeps
/// the old word byte for byte (`"part"`), so every recorded golden stays as it is and the `'"<flag>"','"` opening
/// and `"'` closing that `redact_wrapped` matches do not move.
fn windows_argument(part: &str) -> String {
    let mut word = String::with_capacity(part.len() + 2);
    word.push('"');
    let mut backslashes = 0usize;
    for c in part.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                word.push_str(&"\\".repeat(backslashes * 2 + 1));
                word.push('"');
                backslashes = 0;
            }
            _ => {
                word.push_str(&"\\".repeat(backslashes));
                word.push(c);
                backslashes = 0;
            }
        }
    }
    word.push_str(&"\\".repeat(backslashes * 2));
    word.push('"');
    word
}

/// The PowerShell form of a command: `-NoProfile Start-Process <runner> -Wait -NoNewWindow -ArgumentList
/// <parts>`. The runner path and each part are single-quoted (verbatim) PowerShell literals. Each argument is
/// Windows-quoted ([`windows_argument`]) and then made a verbatim literal; the runner path is the path wrapped in
/// double quotes, its backslashes not doubled. Start-Process joins `-ArgumentList` with spaces, so
/// CommandLineToArgvW quoting is what makes each part arrive as one argument, backslashes and double quotes
/// intact (measured through the real powershell.exe, 2026-11-29). The delta `powershell-verbatim-literals`: the TS
/// wrote the words as double-quoted, expandable strings, so `$` and a backtick in a value were expanded and
/// `$(..)` ran. The delta `powershell-windows-quoted-arguments`: the TS (and the first Rust form) doubled every
/// backslash and did not escape a `"`, which is not CommandLineToArgvW quoting. A part with no backslash and no
/// double quote is byte for byte the TS word, so for every argument the old form passed intact the runner's
/// command line is the same.
pub fn powershell_command(full_runner_path: &str, parts: &[String]) -> Vec<String> {
    let arguments = parts
        .iter()
        .map(|part| powershell_literal(&windows_argument(part)))
        .collect::<Vec<_>>()
        .join(",");
    let mut command = vec![
        "-NoProfile".to_string(),
        "Start-Process".to_string(),
        powershell_literal(&format!("\"{full_runner_path}\"")),
        "-Wait".to_string(),
        "-NoNewWindow".to_string(),
    ];
    if !arguments.is_empty() {
        command.push("-ArgumentList".to_string());
        command.push(arguments);
    }
    command
}

/// A [`powershell_command`] that ends with the exit code of the program it ran. `Start-Process -Wait` alone ends with 0
/// whatever that code was (measured 2026-12-29), so a helper that failed read as one that ended well. The words become
/// `-NoProfile exit (Start-Process ... -PassThru -ErrorAction Stop ).ExitCode`. The code is read once the command is over:
/// piped on, the process object arrives before the program has ended and has no code yet. `Stop` keeps a program that
/// cannot be started at exit code 1; without it the missing object's code would read as 0.
///
/// Only a helper's spawn gets it, and only one that still goes through PowerShell ([`starts_without_powershell`]). A game's exit code is its own business (many end with another code than 0), and the
/// logged command line stays the plain form.
fn passing_the_exit_code(command: Vec<String>) -> Vec<String> {
    let mut out = Vec::with_capacity(command.len() + 5);
    for word in command {
        if word == "Start-Process" && out.len() == 1 {
            out.push("exit".to_string());
            out.push("(Start-Process".to_string());
        } else {
            out.push(word);
        }
    }
    out.extend(["-PassThru", "-ErrorAction", "Stop", ").ExitCode"].map(str::to_string));
    out
}

/// The general-log form of a helper-class runner command (`gamelib.log`, which is uploadable; a game-class run gets
/// [`launch_log_command`] instead): credentials redacted on
/// the unwrapped arguments by exact element, the runner named by its file name, every deep absolute
/// argument reduced to its file name, and the env the caller added shown as the names of the variables whose
/// value differs from GameLib's own, appended as ` (env: NAME, NAME)`. On the PowerShell branch the
/// `powershell -NoProfile Start-Process ...` shape is kept, built from the reduced parts.
///
/// The credential redaction never runs on the reduced runner name: a runner whose file name is
/// `powershell` would otherwise select the wrapped-shape redaction and leave a plain `--password` value.
fn general_log_command(
    parts: &[String],
    runner_path: &str,
    powershell: bool,
    env: &[(String, String)],
    own_env: &BTreeMap<String, String>,
    home: &str,
) -> String {
    let reduced: Vec<String> = redact_parts(parts)
        .iter()
        .map(|part| reduce_part_in_home(part, home))
        .collect();
    let runner = file_name_of(runner_path);
    let mut words: Vec<String> = if powershell {
        let mut words = vec!["powershell".to_string()];
        words.extend(powershell_command(runner, &reduced));
        words
    } else {
        let mut words = vec![runner.to_string()];
        words.extend(reduced);
        words
    };
    for word in &mut words {
        *word = quote_if_necessary(word);
    }
    let mut command = words.join(" ");
    push_env_names(&mut command, env, own_env);
    command
}

/// The count wording of a command line whose arguments are not written: `args=<redacted N>`. It is the 87-61
/// engine-log redactor's rule-4 shape (`engine_log.rs`, `EngineLineRedactor::redact`), so a launch line reads like an
/// engine line.
pub(crate) fn redacted_argument_count(count: usize) -> String {
    format!("args=<redacted {count}>")
}

/// Appends ` (env: NAME, NAME)`, the names of the caller's variables whose value differs from GameLib's own.
fn push_env_names(
    command: &mut String,
    env: &[(String, String)],
    own_env: &BTreeMap<String, String>,
) {
    let names = changed_env_names(env, own_env);
    if !names.is_empty() {
        command.push_str(&format!(" (env: {})", names.join(", ")));
    }
}

/// The launch form of a command line (`gamelib.log`, which is uploadable), for a game-class run (quick 261129-21r,
/// the todo `launch-command-log-line-carries-the-raw-home-path-and-env`): the runner by file name, the arguments
/// as `args=<redacted N>` (N the non-empty caller parts) and the env names, as [`general_log_command`] writes
/// them. No argument text is left, so no home path can be: the Proton or umu `--wrapper` value is one element that
/// opens with a quote and a typed launcher argument can hold a path anywhere, which no whole-element reduction
/// catches. On the PowerShell branch the line names the runner, not `powershell`, because no argument shape is
/// left to show.
fn launch_log_command(
    runner_path: &str,
    part_count: usize,
    env: &[(String, String)],
    own_env: &BTreeMap<String, String>,
) -> String {
    let mut command = format!(
        "{} {}",
        quote_if_necessary(file_name_of(runner_path)),
        redacted_argument_count(part_count)
    );
    push_env_names(&mut command, env, own_env);
    command
}

/// What Node's `spawn` throws for a batch file started without a shell (an errno exception: the syscall and the
/// code, no file name).
pub const BATCH_REFUSAL: &str = "spawn EINVAL";

/// Whether `program` names a batch file (`.bat` or `.cmd`, in any case), the way Node's spawn check reads it.
pub fn is_batch_file(program: &str) -> bool {
    let lower = program.to_ascii_lowercase();
    lower.ends_with(".bat") || lower.ends_with(".cmd")
}

/// The log text for a batch file the direct Windows path refuses (one line). It names the file by
/// [`file_name_of`] only, because the general log never carries a directory: a Windows path can hold the user's
/// profile name, the same reduction `general_log_command` applies.
pub fn batch_refusal_explanation(program: &str) -> String {
    format!(
        "Cannot start \"{}\": batch-file launch targets (.bat, .cmd) are not supported on the direct launch path, \
         which GameLib takes when powershell.exe is not on PATH, because cmd.exe argument quoting is an injection \
         risk (T-88.2-20). Point the launch target at an executable instead.",
        file_name_of(program)
    )
}

/// The name Node reports for a signal number (Linux numbering, which macOS shares for the ones that
/// end a child in practice); a number with no common name is `SIG<n>`.
pub fn signal_name(number: i32) -> String {
    match number {
        1 => "SIGHUP",
        2 => "SIGINT",
        3 => "SIGQUIT",
        4 => "SIGILL",
        6 => "SIGABRT",
        8 => "SIGFPE",
        9 => "SIGKILL",
        11 => "SIGSEGV",
        13 => "SIGPIPE",
        14 => "SIGALRM",
        15 => "SIGTERM",
        other => return format!("SIG{other}"),
    }
    .to_string()
}

// ---------------------------------------------------------------------------------------------
// The handler's verdict
// ---------------------------------------------------------------------------------------------

/// Keeps the strongest verdict of the texts noted under `key`. An empty key notes nothing.
fn note_verdict_in(tables: &RunnerTables, key: &str, verdict: HandlerVerdict) {
    if key.is_empty() {
        return;
    }
    let mut verdicts = lock(&tables.handler_verdicts);
    let kept = verdicts
        .entry(key.to_string())
        .or_insert(HandlerVerdict::Nothing);
    *kept = (*kept).max(verdict);
}

fn take_verdict_in(tables: &RunnerTables, key: &str) -> HandlerVerdict {
    lock(&tables.handler_verdicts)
        .remove(key)
        .unwrap_or(HandlerVerdict::Nothing)
}

fn clear_verdict_in(tables: &RunnerTables, key: &str) {
    lock(&tables.handler_verdicts).remove(key);
}

/// Notes what the error handler does with a text of the run whose abort id is `key`, as a run does itself; a
/// test double that answers a result without running the runner calls it in the run's place.
pub fn note_handler_verdict(ctx: &LaunchCtx, key: &str, verdict: HandlerVerdict) {
    note_verdict_in(&ctx.runner, key, verdict);
}

/// The verdict of the runs made under the abort id `key` since it was last taken or cleared, and forgets it.
pub fn take_handler_verdict(ctx: &LaunchCtx, key: &str) -> HandlerVerdict {
    take_verdict_in(&ctx.runner, key)
}

/// Forgets what an earlier run under the abort id `key` left.
pub fn clear_handler_verdict(ctx: &LaunchCtx, key: &str) {
    clear_verdict_in(&ctx.runner, key);
}

// ---------------------------------------------------------------------------------------------
// The run
// ---------------------------------------------------------------------------------------------

/// What one run, once started, needs to the end.
struct Run {
    ctx: LaunchCtx,
    program: String,
    argv: Vec<String>,
    cwd: Option<String>,
    env: Vec<(String, String)>,
    safe_command: String,
    /// The general-log form of the command (`gamelib.log` only; see [`general_log_command`]).
    general_command: String,
    app_name: String,
    runner: RunnerName,
    log_prefix: Prefix,
    skip_error_handler: bool,
    /// The abort id the call asked for, which its handler verdicts are kept under.
    verdict_key: String,
    abort: CancellationToken,
    targets: Arc<Mutex<LogTargets>>,
    log_sanitizer: Option<LogSanitizer>,
    output: Arc<dyn OutputSink>,
    stdout: Arc<Mutex<ByteWindow>>,
    stderr: Arc<Mutex<ByteWindow>>,
    /// The bundle of the app a game run has macOS start ([`call_runner_opening_app`]).
    opened_app: Option<PathBuf>,
    /// Windows: a game run starts without a console window.
    hide_console: bool,
}

/// The log writers of a sanitized call: one [`SanitizedStream`] per pipe, so a line cut by a read waits
/// for its LF before it is answered (quick 261205-8rk).
struct SanitizedLog {
    targets: Arc<Mutex<LogTargets>>,
    log: Arc<dyn LaunchLogSink>,
    stdout: SanitizedStream,
    stderr: SanitizedStream,
}

impl SanitizedLog {
    /// Hands `text` to the writers. An empty text submits nothing, so a wholly held read writes no empty
    /// entry and claims no rotation.
    fn submit(&self, text: &str) {
        if text.is_empty() {
            return;
        }
        let mut targets = lock(&self.targets);
        if !targets.is_empty() {
            self.log
                .submit(targets.batches(|_| vec![Entry::Raw(text.to_string())]));
        }
    }

    fn write(&mut self, pipe: Pipe, text: &str) {
        // The guard is a temporary dropped at the end of this `if`, never held across `submit`: std's
        // `Mutex` is not reentrant. With no writer nothing is fed, so nothing is held.
        if lock(&self.targets).is_empty() {
            return;
        }
        let answer = match pipe {
            Pipe::Stdout => self.stdout.feed(text),
            Pipe::Stderr => self.stderr.feed(text),
        };
        self.submit(&answer);
    }
}

/// The end of the stream. The run's `ChunkSink` owns this struct, and gamelib-proc's `run_spec` drops that
/// sink when its `end` block leaves: after both pipes drain, or on cancel, timeout or shutdown.
/// `execute_game`'s sink is dropped with `capture::tail`'s callback. So this drop is the end of the stream
/// on every path, and what each pipe still holds is written here (stdout's before stderr's), never lost.
/// It spawns nothing and only hands batches to the writer (a channel send).
impl Drop for SanitizedLog {
    fn drop(&mut self) {
        let stdout = self.stdout.finish();
        self.submit(&stdout);
        let stderr = self.stderr.finish();
        self.submit(&stderr);
    }
}

/// The chunk callback of a run: each chunk to the caller's writers (through `sanitizer` when the call
/// names one), then the observer, then the window. The sanitizer sees the writers' text only; the
/// observer and the window get the chunk as the pipe delivered it, at once (the TS order in `onChunk`).
/// A named sanitizer sees the writers' text through one held stream per pipe ([`SanitizedLog`]): a line
/// cut by a read waits for its LF, and what is still held is written when the sink is dropped (delta
/// `auth-sanitizers-hold-a-cut-line-and-redact-by-key-where-no-line-parses`). The byte window keeps the
/// last `WINDOW_BYTES` of each stream raw; a result trims each stream's tail once (quick 261129-adr,
/// 261129-adt).
fn chunk_callback(
    targets: Arc<Mutex<LogTargets>>,
    sanitizer: Option<LogSanitizer>,
    log: Arc<dyn LaunchLogSink>,
    output: Arc<dyn OutputSink>,
    stdout: Arc<Mutex<ByteWindow>>,
    stderr: Arc<Mutex<ByteWindow>>,
) -> ChunkSink {
    let mut sanitized = sanitizer.map(|sanitizer| SanitizedLog {
        targets: Arc::clone(&targets),
        log: Arc::clone(&log),
        stdout: SanitizedStream::new(sanitizer),
        stderr: SanitizedStream::new(sanitizer),
    });
    Box::new(move |pipe, text| {
        match sanitized.as_mut() {
            Some(sanitized) => sanitized.write(pipe, text),
            None => {
                let mut targets = lock(&targets);
                if !targets.is_empty() {
                    log.submit(targets.batches(|_| vec![Entry::Raw(text.to_string())]));
                }
            }
        }
        output.chunk(pipe, text);
        let window = match pipe {
            Pipe::Stdout => &stdout,
            Pipe::Stderr => &stderr,
        };
        lock(window).push(text);
    })
}

impl Run {
    /// Hands `error` to the error handler, and keeps what the handler does with it under `verdict_key`.
    ///
    /// The result a failed run answers carries none of the output the handler judged (empty stdout, the classified
    /// message as stderr), so the verdict is kept here for the launch that started the run, under the abort id the
    /// launch named: the app name parsed from an argv is not always the launch's app (a nile `--` tail, Cyberpunk
    /// with mods) (G-92.2-2, the 92.2-28 plan check).
    fn error_handler(&self, error: &str) {
        if self.skip_error_handler {
            return;
        }
        note_verdict_in(
            &self.ctx.runner,
            &self.verdict_key,
            HandlerVerdict::of(error, &self.app_name),
        );
        match &self.ctx.errors {
            Some(handler) => handler.handle(error, &self.app_name, self.runner),
            // No recorder: the production handler, which tells the user (88.2-09).
            None => super::error_handler::handle_in_background(
                &self.ctx,
                error,
                &self.app_name,
                self.runner,
            ),
        }
    }

    /// The chunk callback of this run (see [`chunk_callback`]).
    fn chunk_sink(&self) -> ChunkSink {
        chunk_callback(
            Arc::clone(&self.targets),
            self.log_sanitizer,
            Arc::clone(&self.ctx.log_sink),
            Arc::clone(&self.output),
            Arc::clone(&self.stdout),
            Arc::clone(&self.stderr),
        )
    }

    /// A line this run writes about itself: to the general log, and to the sink that keeps the runner's log
    /// ([`OutputSink::log_line`]). Never a chunk, a window or a result's text.
    fn report(&self, level: Level, line: &str) {
        self.ctx.log_sink.general(self.log_prefix, level, line);
        self.output.log_line(level, line);
    }

    /// `classifyFailure`.
    fn classify_failure(&self, message: &str, intended: bool) -> ExecResult {
        if intended || self.abort.is_cancelled() {
            self.report(
                Level::Info,
                &format!("Abort command \"{}\"", self.general_command),
            );
            return ExecResult {
                stdout: String::new(),
                stderr: String::new(),
                full_command: self.safe_command.clone(),
                error: None,
                abort: Some(true),
            };
        }
        self.error_handler(message);
        self.report(
            Level::Error,
            &format!(
                "Error running command \"{}\": {}",
                self.general_command,
                reduce_in_text(message, &self.program)
            ),
        );
        ExecResult {
            stdout: String::new(),
            stderr: message.to_string(),
            full_command: self.safe_command.clone(),
            error: Some(message.to_string()),
            abort: None,
        }
    }

    /// Refuses a batch file on the direct Windows path. Since 2026-12-04 (quick 261204-qmr, a user decision) the
    /// refusal stays and explains itself: the explanation is logged first, then the unchanged classified failure
    /// (Node's `spawn EINVAL`) is returned, so it lands immediately before `Error running command`.
    fn refuse_batch_file(&self) -> ExecResult {
        let explanation = batch_refusal_explanation(&self.program);
        // The caller's writers (the game's launch log) carry the header and nothing after it otherwise.
        {
            let mut targets = lock(&self.targets);
            if !targets.is_empty() {
                let (ts, tz) = self.ctx.log_sink.stamp();
                let batches = targets.batches(|_| {
                    vec![Entry::Line {
                        ts,
                        tz,
                        level: Level::Error,
                        prefix: Prefix::General,
                        msg: explanation.clone(),
                    }]
                });
                self.ctx.log_sink.submit(batches);
            }
        }
        self.report(Level::Error, &explanation);
        self.classify_failure(BATCH_REFUSAL, false)
    }

    async fn execute(&self) -> ExecResult {
        let mut spec = ProcSpec::new(RUNNER_LABEL, self.program.clone());
        spec.argv = self.argv.clone();
        spec.env = self.env.clone();
        spec.replace_env = true;
        spec.cwd = self.cwd.as_ref().map(PathBuf::from);
        // No timeout: a store CLI download or install runs as long as the transfer takes; the user
        // cancels through the abort id.
        spec.timeout = None;
        // The result is built from the byte windows, so the runner's own capture is not kept.
        spec.max_buffer = 0;
        spec.cancel = Some(self.abort.clone());
        // Only a helper run comes here (a game goes through `execute_game`): the store CLIs are console programs, and
        // each run would open a console window in front of GameLib on Windows.
        spec.hide_window = true;
        spec.read_chunk = RUNNER_READ_CHUNK;

        let out = self
            .ctx
            .engine
            .proc
            .run_streamed(spec, self.chunk_sink())
            .await;

        // The spawn seam answers no code, no signal and no flag when the program could not be started.
        if out.code.is_none() && out.signal.is_none() && !out.cancelled && !out.timed_out {
            return self.classify_failure(&out.stderr, false);
        }

        // The raw window text, stdout then stderr: the line-scoped rules read the child's own line ends.
        let joined = format!("{}{}", lock(&self.stdout).text(), lock(&self.stderr).text());
        self.error_handler(&joined);

        // Ended by the abort id, a tracked kill or the app shutdown: a cancellation, never an error.
        if out.cancelled {
            return self.classify_failure("aborted", true);
        }
        self.settle(out.code, out.signal)
    }

    /// The result of a run that ended on its own: a signal and a non-zero exit are errors (a store CLI that
    /// caught SIGTERM and failed, or an abort when the user cancelled), anything else is each window's text, joined and trimmed once.
    fn settle(&self, code: Option<i32>, signal: Option<i32>) -> ExecResult {
        if let Some(signal) = signal {
            return self.classify_failure(
                &format!("Process terminated with signal {}", signal_name(signal)),
                false,
            );
        }
        if let Some(code) = code {
            if code != 0 {
                return self.classify_failure(&format!("Process exited with code {code}"), false);
            }
        }
        // For the runner's log only: `gamelib.log` writes no line for a run that ended well, and the runner goldens
        // pin its lines. A game's run can end with no status, so no exit code is claimed then.
        let ended = match code {
            Some(code) => format!("Command ended with exit code {code}"),
            None => "Command ended with no exit code".to_string(),
        };
        self.output.log_line(
            Level::Info,
            &format!("{ended} \"{}\"", self.general_command),
        );
        ExecResult {
            stdout: lock(&self.stdout).trimmed_text(),
            stderr: lock(&self.stderr).trimmed_text(),
            full_command: self.safe_command.clone(),
            error: None,
            abort: None,
        }
    }

    /// The game class (88.2-10, D-05, D-29): the game spawns into its own session (or Game Job) writing a
    /// private capture file, Rust tails the file into the log writers, the observer and the byte window, the run
    /// is registered while it lasts, and it resolves when the game and its group have ended. Nothing in
    /// GameLib holds a pipe to the game. A run dropped by the shutdown token stops tailing and signals
    /// nothing, and the game keeps running.
    async fn execute_game(&self, capture_name: &str, ids: RunIds, end: GameEnd) -> ExecResult {
        // The tables note a game's run as they do a helper's (a recording context keeps the order).
        let tables = &self.ctx.runner;
        tables.note(RunnerEvent::AbortCreate(ids.abort_id.clone()));
        tables.note(RunnerEvent::Track {
            runner: ids.runner.clone(),
            key: ids.key.clone(),
        });
        let _removed = AbortNote {
            tables: Arc::clone(&self.ctx.runner),
            id: ids.abort_id.clone(),
            token: self.abort.clone(),
        };

        let path = capture::capture_path(&self.ctx, self.runner, capture_name);
        if let Err(e) = capture::create_capture(&path) {
            return self.classify_failure(
                &format!("could not create the game's output file: {}", e.kind()),
                false,
            );
        }

        // The merged environment replaces the inherited one, as the helper path does.
        let spawn = GameSpawn {
            program: &self.program,
            argv: &self.argv,
            env: &self.env,
            cwd: self.cwd.as_deref(),
            capture: &path,
            hide_console: self.hide_console,
        };
        let handle = match self.ctx.game_spawner.spawn(&spawn) {
            Ok(handle) => handle,
            Err(e) => {
                // No game exists, so the empty file the spawn was to fill has nothing to keep for.
                capture::discard_capture(&self.ctx, &path);
                return self.classify_failure(&format!("spawn {}: {e}", self.program), false);
            }
        };
        self.output.spawned(handle.pid);
        let id = self.ctx.registry.register_game_opening(
            ids,
            self.ctx.engine.clock.now_ms(),
            self.abort.clone(),
            handle,
            self.opened_app.clone(),
        );
        let _registered = GameGuard::new(Arc::clone(&self.ctx.registry), id);
        let Some(entry) = self.ctx.registry.entry(id) else {
            return failed_to_run(&self.safe_command, "the game's run was not registered");
        };
        // A funnel launch leaves its record before this run waits on anything (88.3-07, D-08).
        // The offset is tracked only when the output goes, unsanitized, to the game's own launch log.
        let session = record::record_game_spawn(&self.ctx, &entry, &|target| {
            self.log_sanitizer.is_none() && lock(&self.targets).writes_to(target)
        });
        let mut keeper = record::CaptureOffsetKeeper::new(session, 0);

        let (done, finished) = watch::channel(false);
        let mut chunk = self.chunk_sink();
        let tail = capture::tail(
            &path,
            0,
            move |text| chunk(Pipe::Stdout, text),
            |offset| keeper.report(&self.ctx, offset),
            finished,
        );
        let token = self.ctx.engine.shutdown.token();
        let mut member_keeper = record::MemberKeeper::new();
        let wait = async {
            // The group's members are kept in the record (Pitfall 10), when due and off this task (88.3 WR-15).
            let mut keep_members = || {
                if let Some(session) = session {
                    member_keeper.keep(&self.ctx, session, &entry);
                }
            };
            let ended = end::wait_end_observed(&entry, end, &token, &mut keep_members).await;
            // The final drain of the capture file runs after this.
            let _ = done.send(true);
            ended
        };
        let (_, ended) = tokio::join!(tail, wait);

        let status = match ended {
            Ended::Finished(status) => status,
            // GameLib is going away; the reply is dropped and the game is left running. The tail has drained,
            // and the record keeps the offset it reached for the re-adoption.
            Ended::Shutdown => {
                keeper.flush(&self.ctx);
                if let Some(session) = session {
                    member_keeper.flush(&self.ctx, session, Some(&entry));
                }
                return ExecResult {
                    stdout: String::new(),
                    stderr: String::new(),
                    full_command: self.safe_command.clone(),
                    error: None,
                    abort: Some(true),
                };
            }
        };
        // Reached only on `Ended::Finished`: the tail has drained the file to its end and the game is over,
        // so nothing can re-adopt it and nothing reads the file again. A shutdown, a dropped run or a crash
        // never gets here, and the file stays for the re-adoption.
        capture::discard_capture(&self.ctx, &path);
        // The raw window text, stdout then stderr: the line-scoped rules read the child's own line ends.
        let joined = format!("{}{}", lock(&self.stdout).text(), lock(&self.stderr).text());
        self.error_handler(&joined);
        // Ended by a registry kill (a stop, a quit) or by the abort id: a cancellation, never an error.
        if entry.was_killed() || self.abort.is_cancelled() {
            return self.classify_failure("aborted", true);
        }
        let (code, signal) = match status {
            Some(status) => (status.code(), exit_signal(&status)),
            None => (None, None),
        };
        // The player closed a console game's window: they ended the game, as a stop does, and it is no failed launch.
        if code == Some(CONSOLE_CLOSED_EXIT) {
            return self.classify_failure("console closed", true);
        }
        self.settle(code, signal)
    }
}

/// The signal that ended a child, where the platform has one.
fn exit_signal(status: &std::process::ExitStatus) -> Option<i32> {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        status.signal()
    }
    #[cfg(not(unix))]
    {
        let _ = status;
        None
    }
}

/// Notes a game run's abort id given back when the run ends, including when it is dropped.
struct AbortNote {
    tables: Arc<RunnerTables>,
    id: String,
    token: CancellationToken,
}

impl Drop for AbortNote {
    fn drop(&mut self) {
        self.tables.note(RunnerEvent::AbortRemove {
            id: self.id.clone(),
            aborted: self.token.is_cancelled(),
        });
    }
}

/// Gives a run's table entries back when it settles, including when it panics.
struct TableGuard {
    ctx: LaunchCtx,
    key: Option<String>,
    serial: u64,
    abort_id: String,
    track: (String, String),
    token: CancellationToken,
    /// The run's entry in the tracked registry, given back with the tables'.
    _helper: GameGuard,
}

impl Drop for TableGuard {
    fn drop(&mut self) {
        let tables = &self.ctx.runner;
        if let Some(key) = &self.key {
            let mut flights = lock(&tables.flights);
            if flights.get(key).is_some_and(|f| f.serial == self.serial) {
                flights.remove(key);
            }
        }
        {
            let mut tracked = lock(&tables.tracked);
            if tracked
                .get(&self.track)
                .is_some_and(|r| r.serial == self.serial)
            {
                tracked.remove(&self.track);
            }
        }
        {
            let mut aborts = lock(&tables.aborts);
            if aborts
                .get(&self.abort_id)
                .is_some_and(|r| r.serial == self.serial)
            {
                aborts.remove(&self.abort_id);
            }
        }
        tables.note(RunnerEvent::AbortRemove {
            id: self.abort_id.clone(),
            aborted: self.token.is_cancelled(),
        });
    }
}

fn failed_to_run(full_command: &str, message: &str) -> ExecResult {
    ExecResult {
        stdout: String::new(),
        stderr: message.to_string(),
        full_command: full_command.to_string(),
        error: Some(message.to_string()),
        abort: None,
    }
}

/// `callRunner` (helper class): runs one runner command and answers its result. Never fails: a spawn
/// failure, a signal and a non-zero exit are the result's `error`, a cancellation its `abort`.
pub async fn call_runner(
    ctx: &LaunchCtx,
    args: RunnerCallArgs,
    host: &RunnerHost,
    sink: Arc<dyn OutputSink>,
) -> ExecResult {
    run_call(ctx, args, host, sink, None).await
}

/// [`call_runner`] for a game run whose program is `/usr/bin/open`, or a wrapper around it: `app_bundle` is the app
/// it has macOS start, which a registry kill of the run then ends too (the app is no part of `open`'s tree). A
/// helper run is not registered as a game, so it ignores the bundle.
///
/// The bundle is an argument here and deliberately no field of [`RunnerCallArgs`]: that struct is decoded from a
/// frame, and a frame must not be able to name an app for GameLib to end.
pub async fn call_runner_opening_app(
    ctx: &LaunchCtx,
    args: RunnerCallArgs,
    host: &RunnerHost,
    sink: Arc<dyn OutputSink>,
    app_bundle: PathBuf,
) -> ExecResult {
    run_call(ctx, args, host, sink, Some(app_bundle)).await
}

async fn run_call(
    ctx: &LaunchCtx,
    args: RunnerCallArgs,
    host: &RunnerHost,
    sink: Arc<dyn OutputSink>,
    opened_app: Option<PathBuf>,
) -> ExecResult {
    let runner = args.runner.name;
    let windows = ctx.engine.platform == Platform::Windows;
    // Read from the non-empty parts: the function skips empty parts itself (quick 261204-9n9).
    let app_name = app_name_from_command_parts(&args.command_parts, runner);
    let log_prefix = Prefix::from_value(&args.runner.log_prefix).unwrap_or(Prefix::General);

    // Necessary to get rid of possible empty entries.
    let mut parts: Vec<String> = args
        .command_parts
        .iter()
        .filter(|p| !p.is_empty())
        .cloned()
        .collect();

    let general_parts = parts.clone();
    let mut bin = args.runner.bin.clone();
    let mut full_runner_path = match args.runner.dir.as_deref().filter(|d| !d.is_empty()) {
        Some(dir) => join_path(windows, dir, &bin),
        None => bin.clone(),
    };

    // macOS and Linux: spawning an executable in the current working directory requires a `./`.
    let dir_set = args.runner.dir.as_deref().is_some_and(|d| !d.is_empty());
    if !windows && !bin.starts_with('/') && dir_set {
        bin = format!("./{bin}");
    }

    // On Windows, `Start-Process -Wait` waits for the process and its children, provided PowerShell is
    // available. A store helper has no child to wait for and is started itself.
    let use_powershell = windows
        && !starts_without_powershell(runner, args.spawn_class, &parts, &full_runner_path)
        && *ctx
            .runner
            .powershell
            .get_or_init(|| powershell_on_path(&host.path));
    let general_runner_path = full_runner_path.clone();
    let program = program_to_spawn(windows, use_powershell, &bin, &full_runner_path);
    if use_powershell {
        parts = powershell_command(&full_runner_path, &parts);
        full_runner_path = "powershell".to_string();
    }

    let safe_command =
        get_runner_call_without_credentials(&parts, &args.env.0, &host.env, &full_runner_path);

    let general_command = if args.spawn_class == SpawnClassArg::Game {
        launch_log_command(
            &general_runner_path,
            general_parts.len(),
            &args.env.0,
            &host.env,
        )
    } else {
        general_log_command(
            &general_parts,
            &general_runner_path,
            use_powershell,
            &args.env.0,
            &host.env,
            &ctx.engine.paths.user_home.to_string_lossy(),
        )
    };

    let prefix = format!(
        "{}:",
        args.log_message_prefix
            .as_deref()
            .unwrap_or("Running command")
    );
    let running = format!("{prefix} {general_command}");
    ctx.log_sink.general(log_prefix, Level::Info, &running);
    sink.log_line(Level::Info, &running);

    // The command line (and `Game Output:`) to each of the caller's writers, one writer after the other.
    let targets = Arc::new(Mutex::new(LogTargets::resolve(args.log_targets.clone())));
    {
        let mut targets = lock(&targets);
        if !targets.is_empty() {
            let (ts, tz) = ctx.log_sink.stamp();
            let header = [prefix.as_str(), safe_command.as_str(), "\n\n"]
                .iter()
                .filter(|part| !part.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" ");
            let line = |msg: String| Entry::Line {
                ts,
                tz,
                level: Level::Info,
                prefix: Prefix::General,
                msg,
            };
            let batches = targets.batches(|_| {
                let mut entries = vec![line(header.clone())];
                if !app_name.is_empty() {
                    entries.push(line("Game Output:".to_string()));
                }
                entries
            });
            ctx.log_sink.submit(batches);
        }
    }

    // Identical commands in flight share one run (the key is the runner and the parts, comma-joined).
    let joinable = !args.observe;
    let key = format!("{} {}", runner.as_str(), parts.join(","));
    let serial = ctx.runner.next_serial();
    let abort_id = args
        .abort_id
        .clone()
        .filter(|id| !id.is_empty())
        .or_else(|| (!app_name.is_empty()).then(|| app_name.clone()))
        .unwrap_or_else(|| format!("runner-{serial}"));
    let track_key = args.track_key.clone().unwrap_or_else(|| abort_id.clone());
    let abort = CancellationToken::new();

    let mut env: BTreeMap<String, String> = host.env.clone();
    for (key, value) in &args.env.0 {
        env.insert(key.clone(), value.clone());
    }
    let capture_name = capture_name_of(&app_name, &track_key);
    // The store CLI and PowerShell are console programs; only a console game needs their window. A sideloaded game is
    // the runner itself. A store game whose program is unknown is taken for a GUI program.
    let hide_console = windows && args.spawn_class == SpawnClassArg::Game && {
        let game_program = args.game_program.clone().or_else(|| {
            (runner == RunnerName::Sideload).then(|| PathBuf::from(&general_runner_path))
        });
        !game_program.is_some_and(|program| needs_console(&program))
    };

    let argv = if use_powershell && args.spawn_class != SpawnClassArg::Game {
        passing_the_exit_code(parts)
    } else {
        parts
    };
    let run = Run {
        ctx: ctx.clone(),
        program,
        argv,
        cwd: args
            .cwd
            .clone()
            .filter(|c| !c.is_empty())
            .or_else(|| args.runner.dir.clone()),
        env: env.into_iter().collect(),
        safe_command: safe_command.clone(),
        general_command,
        app_name,
        runner,
        log_prefix,
        skip_error_handler: args.skip_error_handler,
        verdict_key: abort_id.clone(),
        abort: abort.clone(),
        targets,
        log_sanitizer: args.log_sanitizer,
        output: sink,
        stdout: Arc::new(Mutex::new(ByteWindow::new())),
        stderr: Arc::new(Mutex::new(ByteWindow::new())),
        opened_app,
        hide_console,
    };

    // Node 18.20.2 and later (the project needs 22) refuses to start a batch file without a shell: `spawn` throws
    // `spawn EINVAL` (an errno exception, which names no file), inside the TS runner's promise, so the call fails
    // with that text. Rust's std would run the file through cmd.exe, whose argument rules are an injection surface
    // of their own (T-88.2-20). The direct path copies Node, so the outcome is the same on both runtimes.
    // `Start-Process` (the PowerShell form) does run a batch file, so that form is unchanged. Since 2026-12-04
    // (quick 261204-qmr, a user decision) batch files stay refused here, not run through cmd.exe and not rerouted to
    // the PowerShell form; the refusal writes an explanation to the logs, and the result keeps Node's text, which
    // `windows_quoting.rs` pins.
    if windows && !use_powershell && is_batch_file(&run.program) {
        return run.refuse_batch_file();
    }

    // A game is the user's process: it never joins another run (single flight is the TS's until 88.3), is
    // registered in the tracked registry rather than the helper tables, and is tailed in this call.
    if args.spawn_class == SpawnClassArg::Game {
        let ids = RunIds {
            runner: runner.as_str().to_string(),
            key: track_key,
            abort_id,
            stream_id: args.stream_id.clone(),
        };
        return run
            .execute_game(&capture_name, ids, GameEnd::default())
            .await;
    }

    let (sender, receiver) = watch::channel::<Option<ExecResult>>(None);

    // Join a run in flight, or become the run: decided under one lock, with no await inside it.
    let mut helper_entry = None;
    let mut registered_id = abort_id.clone();
    let joined = {
        let mut flights = lock(&ctx.runner.flights);
        let existing = joinable
            .then(|| flights.get(&key).map(|flight| flight.result.clone()))
            .flatten();
        if existing.is_none() {
            if joinable {
                flights.insert(
                    key.clone(),
                    Flight {
                        serial,
                        result: receiver,
                    },
                );
            }
            {
                let mut aborts = lock(&ctx.runner.aborts);
                // WR-01: under the aborts lock (claims after it), so the claim cannot change between the choice and
                // the insert. A run that does not hold the id's claim never takes the holder's entry.
                registered_id = registered_id_for(&ctx.runner, &abort_id, serial);
                aborts.insert(
                    registered_id.clone(),
                    Registered {
                        serial,
                        token: abort.clone(),
                    },
                );
            }
            // Tell the caller's idle watch which id its run was registered under (it ends the run by this id).
            let _ = REGISTERED_AS.try_with(|slot| slot.set(registered_id.clone()));
            lock(&ctx.runner.tracked).insert(
                (runner.as_str().to_string(), track_key.clone()),
                Registered {
                    serial,
                    token: abort.clone(),
                },
            );
            helper_entry = Some(ctx.registry.register_helper(
                RunIds {
                    runner: runner.as_str().to_string(),
                    key: track_key.clone(),
                    abort_id: registered_id.clone(),
                    stream_id: args.stream_id.clone(),
                },
                abort.clone(),
            ));
        }
        existing
    };
    if let Some(mut shared) = joined {
        let lost = "the shared runner call ended without a result";
        return match shared.wait_for(Option::is_some).await {
            Ok(done) => done
                .clone()
                .unwrap_or_else(|| failed_to_run(&safe_command, lost)),
            Err(_) => failed_to_run(&safe_command, lost),
        };
    }
    ctx.runner
        .note(RunnerEvent::AbortCreate(registered_id.clone()));
    ctx.runner.note(RunnerEvent::Track {
        runner: runner.as_str().to_string(),
        key: track_key.clone(),
    });

    let guard = TableGuard {
        ctx: ctx.clone(),
        key: joinable.then(|| key.clone()),
        serial,
        abort_id: registered_id,
        track: (runner.as_str().to_string(), track_key),
        token: abort,
        _helper: GameGuard::helper(
            Arc::clone(&ctx.registry),
            helper_entry.expect("a run that did not join registered itself"),
        ),
    };

    // The run is its own task, so a caller that drops its future neither stops the child nor strands
    // the calls that joined it.
    let task = tokio::spawn(async move {
        let result = run.execute().await;
        // The entry leaves the table before anyone is told, so a call made after the result is a new run.
        drop(guard);
        let _ = sender.send(Some(result.clone()));
        result
    });
    match task.await {
        Ok(result) => result,
        Err(_) => failed_to_run(&safe_command, "the runner call ended unexpectedly"),
    }
}

/// Whether `abort_id` is held: an op has claimed it ([`claim_abort_id`]) or a run is registered under it. This is the TS
/// `aborts.has(appName)`, which was true for the whole of an install or update and not only while a child was running.
/// Reads the tables [`run_abort`] and the claims use and changes neither.
pub fn has_abort(ctx: &LaunchCtx, abort_id: &str) -> bool {
    held_in(&ctx.runner, abort_id)
}

fn held_in(tables: &RunnerTables, abort_id: &str) -> bool {
    // `aborts` before `claims`, the order `claim_in` takes them in.
    let aborts = lock(&tables.aborts);
    aborts.contains_key(abort_id) || lock(&tables.claims).contains_key(abort_id)
}

/// Ends the run registered under `abort_id` (the TS `abortController.abort()`): the run answers
/// `{ abort: true }`. `false` when nothing is registered under that id.
pub fn run_abort(ctx: &LaunchCtx, abort_id: &str) -> bool {
    match lock(&ctx.runner.aborts).get(abort_id) {
        Some(registered) => {
            registered.token.cancel();
            true
        }
        None => false,
    }
}

/// An abort id an op holds for the whole of its work (an Epic install or update), so one cancel by that id ends the one
/// run the op has, and a second op under the same id is refused rather than registered over the first. Given back when
/// dropped, however the op ended.
///
/// A run under a claimed id registers under that id only when it is the holder's (run inside [`AbortClaim::scope`], as
/// the op's own body is); any other run under the id (a game page's `legendary info` read while the install is in
/// flight) registers under a derived id, so it can never take the holder's abort entry, a cancel by the app name ends
/// the op and not the read, and the read's guard gives back nothing of the op's (WR-01).
pub struct AbortClaim {
    tables: Arc<RunnerTables>,
    id: String,
    ticket: u64,
}

impl AbortClaim {
    /// Runs `future` as the claim holder's work: a runner call made inside it (in the same task, before any spawn)
    /// under this claim's id registers under the id itself.
    pub async fn scope<F: Future>(&self, future: F) -> F::Output {
        HOLDER
            .scope(
                Holder {
                    tables: Arc::as_ptr(&self.tables) as usize,
                    id: self.id.clone(),
                    ticket: self.ticket,
                },
                future,
            )
            .await
    }
}

impl Drop for AbortClaim {
    fn drop(&mut self) {
        let mut claims = lock(&self.tables.claims);
        if claims.get(&self.id) == Some(&self.ticket) {
            claims.remove(&self.id);
        }
    }
}

/// Who the current task's work is held for: the tables, the claimed id and the claim's ticket.
struct Holder {
    tables: usize,
    id: String,
    ticket: u64,
}

tokio::task_local! {
    static HOLDER: Holder;
}

tokio::task_local! {
    static REGISTERED_AS: Arc<OnceLock<String>>;
}

/// Runs `future` (a runner call) with `slot` as the place the call reports the abort id it registered its run under: a
/// call that becomes the run sets it (once; a call that joins another's run registers nothing and sets nothing). A
/// caller that ends its run by id (the D-51 idle watch) reads it, because a run that did not hold its app's claim is
/// registered under a derived id, not the id it asked for (WR-01). A runner that registers nothing leaves it unset.
pub async fn with_registered_id<F: Future>(slot: Arc<OnceLock<String>>, future: F) -> F::Output {
    REGISTERED_AS.scope(slot, future).await
}

/// The id a run that became the run registers under: `abort_id` itself when nobody claims it or the current task holds
/// the claim, else `<abort id>/unclaimed-<serial>`. Called with the `aborts` lock held.
fn registered_id_for(tables: &Arc<RunnerTables>, abort_id: &str, serial: u64) -> String {
    let claimed = lock(&tables.claims).get(abort_id).copied();
    let held = match claimed {
        None => true,
        Some(ticket) => HOLDER
            .try_with(|h| {
                h.tables == Arc::as_ptr(tables) as usize && h.id == abort_id && h.ticket == ticket
            })
            .unwrap_or(false),
    };
    if held {
        abort_id.to_string()
    } else {
        format!("{abort_id}/unclaimed-{serial}")
    }
}

/// Claims `abort_id` for an op, or `None` when a run is registered under it or another op holds it. The check and the
/// claim are one step under the abort table's lock (no check-then-insert gap), and the claim outlives each run the op
/// makes under the id, so a retry run keeps it and a second op cannot slip in between two runs.
pub fn claim_abort_id(ctx: &LaunchCtx, abort_id: &str) -> Option<AbortClaim> {
    claim_in(&ctx.runner, abort_id)
}

fn claim_in(tables: &Arc<RunnerTables>, abort_id: &str) -> Option<AbortClaim> {
    let aborts = lock(&tables.aborts);
    if aborts.contains_key(abort_id) {
        return None;
    }
    let ticket = tables.next_serial();
    {
        let mut claims = lock(&tables.claims);
        if claims.contains_key(abort_id) {
            return None;
        }
        claims.insert(abort_id.to_string(), ticket);
    }
    drop(aborts);
    Some(AbortClaim {
        tables: Arc::clone(tables),
        id: abort_id.to_string(),
        ticket,
    })
}

/// `run_abort` for a run of either class: a helper through its abort table, a game through the tracked
/// registry (it ends the game's tree through its own handle and the run answers `{ abort: true }`).
/// `false` when nothing answers to `abort_id`.
pub async fn abort_run(ctx: &LaunchCtx, abort_id: &str) -> bool {
    if run_abort(ctx, abort_id) {
        return true;
    }
    ctx.registry
        .abort_game(&ctx.engine.shutdown, abort_id)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::stream::WINDOW_BYTES;

    fn parts(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_string()).collect()
    }

    fn own_env() -> BTreeMap<String, String> {
        [("SAME".to_string(), "1".to_string())]
            .into_iter()
            .collect()
    }

    fn caller_env() -> Vec<(String, String)> {
        vec![
            ("LANG".to_string(), "en_NZ.UTF-8".to_string()),
            ("SAME".to_string(), "1".to_string()),
        ]
    }

    const RUNNER: &str = "/home/u/.config/GameLib/tools/legendary/legendary";

    #[test]
    fn has_abort_is_true_only_while_the_id_is_claimed_or_registered() {
        let tables = Arc::new(RunnerTables::new());
        assert!(!held_in(&tables, "a"), "a free id read as held");
        let claim = claim_in(&tables, "a").expect("a free id is claimed");
        assert!(held_in(&tables, "a"), "a claimed id read as free");
        assert!(!held_in(&tables, "b"), "another id read as held");
        drop(claim);
        assert!(!held_in(&tables, "a"), "a released claim read as held");
        lock(&tables.aborts).insert(
            "a".to_string(),
            Registered {
                serial: 0,
                token: CancellationToken::new(),
            },
        );
        assert!(held_in(&tables, "a"), "a registered run read as free");
        lock(&tables.aborts).remove("a");
        assert!(!held_in(&tables, "a"), "an ended run read as held");
    }

    #[test]
    fn the_strongest_handler_verdict_of_a_key_is_kept_until_it_is_taken() {
        let tables = RunnerTables::new();
        note_verdict_in(&tables, "a", HandlerVerdict::Ignored);
        note_verdict_in(&tables, "a", HandlerVerdict::Nothing);
        assert_eq!(take_verdict_in(&tables, "a"), HandlerVerdict::Ignored);
        assert_eq!(take_verdict_in(&tables, "a"), HandlerVerdict::Nothing);
        note_verdict_in(&tables, "a", HandlerVerdict::Nothing);
        note_verdict_in(&tables, "a", HandlerVerdict::Shown);
        note_verdict_in(&tables, "a", HandlerVerdict::Ignored);
        assert_eq!(take_verdict_in(&tables, "a"), HandlerVerdict::Shown);
        note_verdict_in(&tables, "a", HandlerVerdict::Shown);
        clear_verdict_in(&tables, "a");
        assert_eq!(take_verdict_in(&tables, "a"), HandlerVerdict::Nothing);
        note_verdict_in(&tables, "", HandlerVerdict::Shown);
        assert_eq!(take_verdict_in(&tables, ""), HandlerVerdict::Nothing);
        assert_eq!(take_verdict_in(&tables, "never"), HandlerVerdict::Nothing);
    }

    #[test]
    fn a_claimed_abort_id_is_refused_until_the_claim_drops() {
        let tables = Arc::new(RunnerTables::new());
        let a = claim_in(&tables, "a").expect("a free id is claimed");
        assert!(
            claim_in(&tables, "a").is_none(),
            "a held id was claimed twice"
        );
        assert!(claim_in(&tables, "b").is_some(), "another id was refused");
        drop(a);
        assert!(
            claim_in(&tables, "a").is_some(),
            "a released id was refused"
        );
        // A run registered under the id refuses a claim too (the table is the one place the id is held).
        lock(&tables.aborts).insert(
            "c".to_string(),
            Registered {
                serial: 0,
                token: CancellationToken::new(),
            },
        );
        assert!(
            claim_in(&tables, "c").is_none(),
            "an id in the table was claimed"
        );
    }

    #[tokio::test]
    async fn a_run_registers_under_a_claimed_id_only_inside_the_claims_scope() {
        let tables = Arc::new(RunnerTables::new());
        let a = claim_in(&tables, "a").expect("a free id is claimed");
        // Outside the scope (a read for the app while its op is in flight): a derived id, never the holder's.
        assert_eq!(registered_id_for(&tables, "a", 7), "a/unclaimed-7");
        // Inside the scope (the op's own runs): the id itself.
        a.scope(async {
            assert_eq!(registered_id_for(&tables, "a", 8), "a");
            // An id nobody claimed registers under itself, scope or not.
            assert_eq!(registered_id_for(&tables, "b", 9), "b");
        })
        .await;
        assert_eq!(registered_id_for(&tables, "b", 10), "b");
        // Another claim's scope does not hold this id.
        let b = claim_in(&tables, "b").expect("another id is claimed");
        b.scope(async {
            assert_eq!(registered_id_for(&tables, "a", 11), "a/unclaimed-11");
        })
        .await;
        // The same id on other tables is not this claim's.
        let other = Arc::new(RunnerTables::new());
        let c = claim_in(&other, "a").expect("the other tables' id is free");
        a.scope(async {
            assert_eq!(registered_id_for(&other, "a", 12), "a/unclaimed-12");
        })
        .await;
        drop((b, c));
        drop(a);
        assert_eq!(registered_id_for(&tables, "a", 13), "a");
    }

    #[test]
    fn the_general_log_command_names_the_runner_reduces_paths_and_lists_env_names() {
        let got = general_log_command(
            &parts(&["launch", "/home/u/Games/app-gog", "--token", "s3cret", "/S"]),
            RUNNER,
            false,
            &caller_env(),
            &own_env(),
            "",
        );
        assert_eq!(
            got,
            "legendary launch app-gog --token <redacted> /S (env: LANG)"
        );
    }

    #[test]
    fn without_powershell_windows_spawns_the_absolute_runner_path_never_a_bare_name() {
        let full = join_path(true, "C:\\Tools\\legendary", "legendary.exe");
        assert_eq!(full, "C:\\Tools\\legendary\\legendary.exe");
        assert_eq!(
            program_to_spawn(true, false, "legendary.exe", &full),
            "C:\\Tools\\legendary\\legendary.exe"
        );
        // A runner with no folder is the name its caller gave, as before.
        assert_eq!(program_to_spawn(true, false, "gogdl", "gogdl"), "gogdl");
        // PowerShell and the POSIX `./` form are unchanged.
        assert_eq!(
            program_to_spawn(true, true, "legendary.exe", &full),
            "powershell"
        );
        assert_eq!(
            program_to_spawn(false, false, "./legendary", "/t/legendary/legendary"),
            "./legendary"
        );
    }

    #[test]
    fn only_a_store_helper_with_an_absolute_exe_starts_without_powershell() {
        use {RunnerName::*, SpawnClassArg::*};
        let direct = |runner, class, words: &[&str], path| {
            starts_without_powershell(runner, class, &parts(words), path)
        };
        let exe = "C:\\Game Lib\\legendary.exe";
        for runner in [Legendary, Gog, Nile] {
            assert!(direct(runner, Helper, &["list"], exe));
            assert!(!direct(runner, Game, &["launch", "App"], exe));
        }
        assert!(direct(Legendary, Helper, &[], exe));
        assert!(direct(Legendary, Helper, &["info", "uninstall"], exe));
        assert!(direct(Nile, Helper, &["uninstall", "App"], exe));
        assert!(!direct(Legendary, Helper, &["uninstall", "App", "-y"], exe));
        assert!(!direct(Sideload, Helper, &["x"], exe));
        for path in ["c:/bin/gogdl.EXE", "\\\\server\\share\\gogdl.exe"] {
            assert!(direct(Gog, Helper, &["list"], path), "{path}");
        }
        for path in [
            "C:\\bin\\gogdl.bat",
            "C:\\bin\\gogdl",
            "C:gogdl.exe",
            "\\bin\\gogdl.exe",
            ".\\gogdl.exe",
            "gogdl.exe",
            "",
        ] {
            assert!(!direct(Gog, Helper, &["list"], path), "{path}");
        }
    }

    #[test]
    fn a_helper_command_passes_the_exit_code_on() {
        let command = powershell_command("r.exe", &parts(&["Start-Process", "a b"]));
        assert_eq!(
            passing_the_exit_code(command).join(" "),
            r#"-NoProfile exit (Start-Process '"r.exe"' -Wait -NoNewWindow -ArgumentList '"Start-Process"','"a b"' -PassThru -ErrorAction Stop ).ExitCode"#
        );
    }

    #[test]
    fn the_powershell_general_log_command_keeps_its_shape_with_reduced_parts() {
        let got = general_log_command(
            &parts(&["launch", "/home/u/Games/app-gog", "--token", "s3cret", "/S"]),
            RUNNER,
            true,
            &[],
            &own_env(),
            "",
        );
        let wrapped = powershell_command(
            "legendary",
            &parts(&["launch", "app-gog", "--token", "<redacted>", "/S"]),
        );
        let expected = std::iter::once("powershell".to_string())
            .chain(wrapped)
            .map(|word| quote_if_necessary(&word))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(got, expected);
        assert!(!got.contains("s3cret"), "{got}");
        assert!(!got.contains("/home/u"), "{got}");
    }

    #[test]
    fn every_occurrence_of_a_repeated_flag_is_redacted_in_both_general_log_forms() {
        let argv = ["auth", "--code", "first-synth", "--code", "second-synth"];
        let plain = general_log_command(&parts(&argv), RUNNER, false, &[], &own_env(), "");
        assert_eq!(plain, "legendary auth --code <redacted> --code <redacted>");
        let got = general_log_command(&parts(&argv), RUNNER, true, &[], &own_env(), "");
        let wrapped = powershell_command(
            "legendary",
            &parts(&["auth", "--code", "<redacted>", "--code", "<redacted>"]),
        );
        let expected = std::iter::once("powershell".to_string())
            .chain(wrapped)
            .map(|word| quote_if_necessary(&word))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(got, expected);
        assert!(!got.contains("first-synth"), "{got}");
        assert!(!got.contains("second-synth"), "{got}");
    }

    #[test]
    fn a_launch_names_the_runner_counts_the_arguments_and_lists_env_names() {
        let got = launch_log_command(RUNNER, 6, &caller_env(), &own_env());
        assert_eq!(got, "legendary args=<redacted 6> (env: LANG)");
        assert!(!got.contains("/home/u"), "{got}");
    }

    #[test]
    fn a_launch_line_carries_no_home_path_whatever_the_arguments_hold() {
        // The element a Proton launch carries: a quote first, so it is not a path to a whole-element reduction.
        let proton = "\"/home/u/.steam/compatibilitytools.d/GE-Proton9/proton\" waitforexitandrun";
        let words = parts(&["launch", "app", "--wrapper", proton, "--", "-username=u"]);
        let got = launch_log_command(RUNNER, words.len(), &caller_env(), &own_env());
        assert_eq!(got, "legendary args=<redacted 6> (env: LANG)");
        assert!(!got.contains("/home/u") && !got.contains("Proton"), "{got}");
    }

    #[test]
    fn a_launch_runner_name_with_a_space_is_quoted() {
        let got = launch_log_command("/opt/my tools/run it", 0, &[], &own_env());
        assert_eq!(got, "\"run it\" args=<redacted 0>");
    }

    #[test]
    fn a_launch_with_no_changed_env_has_no_env_suffix() {
        let got = launch_log_command(
            RUNNER,
            2,
            &[("SAME".to_string(), "1".to_string())],
            &own_env(),
        );
        assert_eq!(got, "legendary args=<redacted 2>");
    }

    #[test]
    fn a_launch_counts_the_non_empty_caller_parts() {
        let words = ["launch", "", "app", ""];
        let non_empty = words.iter().filter(|w| !w.is_empty()).count();
        let got = launch_log_command(RUNNER, non_empty, &[], &own_env());
        assert_eq!(got, "legendary args=<redacted 2>");
    }

    #[test]
    fn a_runner_named_powershell_still_has_its_password_redacted() {
        let got = general_log_command(
            &parts(&["login", "--password", "hunter2"]),
            "/opt/tools/powershell",
            false,
            &[],
            &own_env(),
            "",
        );
        assert_eq!(got, "powershell login --password <redacted>");
    }

    #[test]
    fn the_app_name_is_found_per_runner() {
        use RunnerName::*;
        assert_eq!(
            app_name_from_command_parts(&parts(&["launch", "id", "app"]), Gog),
            "app"
        );
        assert_eq!(
            app_name_from_command_parts(&parts(&["download", "app"]), Gog),
            "app"
        );
        assert_eq!(
            app_name_from_command_parts(&parts(&["install", "app", "--x"]), Legendary),
            "app"
        );
        assert_eq!(
            app_name_from_command_parts(&parts(&["launch", "a", "b", "last"]), Nile),
            "last"
        );
        assert_eq!(
            app_name_from_command_parts(&parts(&["launch", "app"]), Sideload),
            ""
        );
        // The word is last: its index is past the end.
        assert_eq!(
            app_name_from_command_parts(&parts(&["launch"]), Legendary),
            ""
        );
    }

    /// The app name is read from the non-empty parts, the argv the runner spawns (quick 261204-9n9,
    /// `app-name-from-filtered-parts`): an empty part neither names the app nor shifts the index past it.
    #[test]
    fn the_app_name_is_read_from_the_non_empty_parts() {
        use RunnerName::*;
        assert_eq!(
            app_name_from_command_parts(&parts(&["install", "app-nile", ""]), Nile),
            "app-nile"
        );
        assert_eq!(
            app_name_from_command_parts(&parts(&["install", "", "app-legendary"]), Legendary),
            "app-legendary"
        );
        assert_eq!(
            app_name_from_command_parts(&parts(&["launch", "", "id", "app-gog"]), Gog),
            "app-gog"
        );
        // The recorded leading-empty case: the finder indexes from the word, so this never moved.
        assert_eq!(
            app_name_from_command_parts(&parts(&["", "launch", "app-legendary"]), Legendary),
            "app-legendary"
        );
    }

    /// Nile's argv builder puts the app id directly before the `--` it adds for the known-fix and caller
    /// arguments, so the name ends there (WR-29).
    #[test]
    fn a_nile_tail_after_the_separator_is_not_the_app_name() {
        let named = |words: &[&str]| app_name_from_command_parts(&parts(words), RunnerName::Nile);
        assert_eq!(
            named(&["launch", "amzn1.app", "--", "-windowed"]),
            "amzn1.app"
        );
        // The tail can hold its own `--`: the first one ends the search.
        assert_eq!(
            named(&["launch", "--flag", "amzn1.app", "--", "a", "--", "b"]),
            "amzn1.app"
        );
        // No separator: the last part, as before.
        assert_eq!(named(&["launch", "amzn1.app"]), "amzn1.app");
        assert_eq!(named(&["install", "amzn1.app", ""]), "amzn1.app");
        // Only the command word precedes the separator (the filtered-parts behaviour).
        assert_eq!(named(&["launch", "--", "x"]), "launch");
    }

    #[test]
    fn a_nile_run_with_a_tail_is_captured_under_its_app_id() {
        let words = parts(&["launch", "amzn1.app", "--", "-windowed"]);
        let app_name = app_name_from_command_parts(&words, RunnerName::Nile);
        assert_eq!(capture_name_of(&app_name, "track"), "amzn1.app");
        // A command that names no app is captured under the tracked key.
        assert_eq!(capture_name_of("", "track"), "track");
    }

    #[test]
    fn join_path_follows_node_path_join() {
        assert_eq!(join_path(false, "/a/b", "bin"), "/a/b/bin");
        assert_eq!(join_path(false, "/a/b/", "/bin"), "/a/b/bin");
        assert_eq!(join_path(false, "/a/b", "../c"), "/a/c");
        assert_eq!(join_path(false, "a", "./b"), "a/b");
        assert_eq!(
            join_path(true, "C:\\tools\\x", "gogdl.exe"),
            "C:\\tools\\x\\gogdl.exe"
        );
        assert_eq!(
            join_path(true, "C:/tools", "gogdl.exe"),
            "C:\\tools\\gogdl.exe"
        );
    }

    /// 91 review WR-01: `..` never pops a drive. Node's `path.win32.join` answers, each.
    #[test]
    fn join_path_keeps_a_drive_root() {
        for (dir, bin, want) in [
            (r"C:\", "..", r"C:\"),
            (r"C:\a", r"..\..\x", r"C:\x"),
            (r"C:\a\..\..", "x", r"C:\x"),
            ("C:/a", "../b", r"C:\b"),
            ("C:", "x", r"C:\x"),
            // Drive-relative: the drive stays, and `..` is kept because the folder it starts from is not known.
            ("C:a", "b", r"C:a\b"),
            ("C:a", "..", "C:."),
            ("C:a", r"..\..\x", r"C:..\x"),
        ] {
            assert_eq!(join_path(true, dir, bin), want, "{dir} {bin}");
        }
        // Posix has no drives.
        assert_eq!(join_path(false, "C:", "../x"), "x");
    }

    #[test]
    fn join_path_keeps_a_unc_root() {
        // Node's `path.win32.join` answers, each.
        assert_eq!(
            join_path(true, "\\\\server\\share\\Games", "app"),
            "\\\\server\\share\\Games\\app"
        );
        assert_eq!(
            join_path(true, "//server/share/Games", "app"),
            "\\\\server\\share\\Games\\app"
        );
        assert_eq!(
            join_path(true, "\\\\server\\share", "..\\x"),
            "\\\\server\\share\\x"
        );
        // Posix has no UNC root: the same text collapses as before.
        assert_eq!(join_path(false, "//a/b", "c"), "/a/b/c");
    }

    #[test]
    fn the_powershell_form_writes_each_word_as_a_verbatim_literal() {
        let got = powershell_command(r#"C:\r\x.exe"#, &parts(&["a b", r#"C:\dir"#]));
        assert_eq!(got[0], "-NoProfile");
        assert_eq!(got[1], "Start-Process");
        // Neither the runner's backslashes nor a part's are doubled: a backslash only changes before a `"`.
        assert_eq!(got[2], r#"'"C:\r\x.exe"'"#);
        assert_eq!(got[3], "-Wait");
        assert_eq!(got[4], "-NoNewWindow");
        assert_eq!(got[5], "-ArgumentList");
        assert_eq!(got[6], r#"'"a b"','"C:\dir"'"#);
        assert_eq!(powershell_command("r", &[]).len(), 5);
    }

    #[test]
    fn each_argument_is_quoted_by_the_command_line_rules() {
        // Runtime values, not Rust escapes: each row is (the part, the word windows_argument writes).
        for (part, want) in [
            (r#"C:\dir\x"#, r#""C:\dir\x""#),
            (r#"C:\my dir\"#, r#""C:\my dir\\""#),
            (r#"\"#, r#""\\""#),
            (r#"a"b"#, r#""a\"b""#),
            (r#"a\"b"#, r#""a\\\"b""#),
            (r#"x y\\"#, r#""x y\\\\""#),
            ("", r#""""#),
            (r#"""#, r#""\"""#),
        ] {
            assert_eq!(windows_argument(part), want, "{part:?}");
        }
        // The word is what the literal wraps: only the five single-quote characters are doubled on top.
        let got = powershell_command("r", &parts(&[r#"it's a\"b"#]));
        assert_eq!(got[6], r#"'"it''s a\\\"b"'"#);
    }

    #[test]
    fn a_part_with_no_backslash_or_double_quote_keeps_the_old_word() {
        // The old word, restated: `'"`, the part with each single-quote character doubled, then `"'`.
        let old_word = |part: &str| {
            let mut word = String::from("'\"");
            for c in part.chars() {
                word.push(c);
                if ['\'', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}'].contains(&c) {
                    word.push(c);
                }
            }
            word.push_str("\"'");
            word
        };
        for part in [
            "launch",
            "two words",
            "$HOME",
            "it's",
            "a\u{2019}b",
            "--flag=v",
            "",
        ] {
            let got = powershell_command("r", &parts(&[part]));
            assert_eq!(got[6], old_word(part), "{part:?}");
        }
    }

    #[test]
    fn a_dollar_or_backtick_in_a_part_is_inside_the_literal_unchanged() {
        let value = "$(x) ${env:A} $HOME `n `$y pa$$word";
        let got = powershell_command("r", &parts(&[value]));
        assert_eq!(got[6], format!("'\"{value}\"'"));
    }

    #[test]
    fn every_character_powershell_reads_as_a_single_quote_is_doubled() {
        for quote in ['\'', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}'] {
            let got = powershell_command("r", &parts(&[&format!("a{quote}b")]));
            assert_eq!(got[6], format!("'\"a{quote}{quote}b\"'"), "{quote:?}");
        }
        // A left double quotation mark is not special to a single-quoted string.
        let got = powershell_command("r", &parts(&["a\u{201c}b"]));
        assert_eq!(got[6], "'\"a\u{201c}b\"'");
        // The runner path is a literal too.
        let got = powershell_command("C:\\it's\\x.exe", &[]);
        assert_eq!(got[2], "'\"C:\\it''s\\x.exe\"'");
    }

    #[test]
    fn a_hostile_password_never_reaches_the_credential_free_powershell_line() {
        for password in [
            "it's",
            "a\"'b",
            "x''y",
            "hu$$ter2",
            "$(Get-Secret)",
            "a`tb",
            "caf\u{2019}e-s3cret",
            r#"q\z9\"#,
            r#"k"j\"m"#,
            r#"v\\"w"#,
        ] {
            let wrapped = powershell_command(
                "C:\\r\\x.exe",
                &parts(&["auth", "--password", password, "--keep"]),
            );
            let got =
                get_runner_call_without_credentials(&wrapped, &[], &BTreeMap::new(), "powershell");
            assert!(got.contains("<redacted>"), "{got}");
            assert!(got.contains("--keep"), "{got}");
            let chars: Vec<char> = password.chars().collect();
            for window in chars.windows(3) {
                let piece: String = window.iter().collect();
                assert!(!got.contains(&piece), "{piece:?} of {password:?} in {got}");
            }
        }
    }

    #[test]
    fn env_accepts_an_object_or_pairs_and_keeps_the_pair_order() {
        let args: RunnerCallArgs = serde_json::from_str(
            r#"{"commandParts":["x"],"runner":{"name":"gog","bin":"b","logPrefix":"Gog"},
                "env":[["B","1"],["A","2"]]}"#,
        )
        .expect("pairs");
        assert_eq!(
            args.env.0,
            vec![
                ("B".to_string(), "1".to_string()),
                ("A".to_string(), "2".to_string())
            ]
        );
        let from_object: RunnerCallArgs = serde_json::from_str(
            r#"{"commandParts":["x"],"runner":{"name":"gog","bin":"b","logPrefix":"Gog"},
                "env":{"B":"1","A":"2"}}"#,
        )
        .expect("object");
        assert_eq!(
            from_object.env.0.first().map(|(k, _)| k.as_str()),
            Some("B")
        );
    }

    #[test]
    fn an_unknown_argument_is_refused() {
        let bad: Result<RunnerCallArgs, _> = serde_json::from_str(
            r#"{"commandParts":[],"runner":{"name":"gog","bin":"b","logPrefix":"Gog"},"extra":1}"#,
        );
        assert!(bad.is_err());
    }

    #[test]
    fn signals_have_node_names() {
        assert_eq!(signal_name(15), "SIGTERM");
        assert_eq!(signal_name(9), "SIGKILL");
        assert_eq!(signal_name(31), "SIG31");
    }

    /// Records what a log sink and an output sink are given.
    #[derive(Default)]
    struct Recorded {
        written: Mutex<Vec<String>>,
        streamed: Mutex<Vec<String>>,
    }

    impl LaunchLogSink for Recorded {
        fn stamp(&self) -> (u64, i32) {
            (0, 0)
        }
        fn submit(&self, batches: Vec<gamelib_log::TargetBatch>) {
            for batch in batches {
                for entry in batch.entries {
                    if let Entry::Raw(text) = entry {
                        lock(&self.written).push(text);
                    }
                }
            }
        }
        fn general(&self, _prefix: Prefix, _level: Level, _msg: &str) {}
    }

    impl OutputSink for Recorded {
        fn chunk(&self, _pipe: Pipe, text: &str) {
            lock(&self.streamed).push(text.to_string());
        }
    }

    fn one_runner_writer() -> Arc<Mutex<LogTargets>> {
        Arc::new(Mutex::new(LogTargets::resolve(vec![LogHandOff {
            target: gamelib_log::frame::FrameTarget {
                kind: "runner".to_string(),
                app_name: None,
                runner: Some("gog".to_string()),
                log_type: None,
            },
            disabled: false,
            rotate: false,
        }])))
    }

    /// The TS `onChunk` order: the log writers get the sanitized text, `onOutput` and the window the raw one.
    #[test]
    fn a_gog_token_reaches_the_log_sanitized_while_the_stream_and_the_window_get_it_raw() {
        let recorded = Arc::new(Recorded::default());
        let stdout = Arc::new(Mutex::new(ByteWindow::new()));
        let stderr = Arc::new(Mutex::new(ByteWindow::new()));
        let mut sink = chunk_callback(
            one_runner_writer(),
            Some(LogSanitizer::GogAuth),
            recorded.clone(),
            recorded.clone(),
            stdout.clone(),
            stderr,
        );
        let chunk = r#"{"access_token":"at-synth","user_id":"u-synth","expires_in":3600}"#;
        sink(Pipe::Stdout, chunk);

        let written = lock(&recorded.written).clone();
        assert_eq!(written.len(), 1);
        assert!(
            !written[0].contains("at-synth") && !written[0].contains("u-synth"),
            "the log got {:?}",
            written[0]
        );
        assert!(written[0].contains("\"access_token\":\"<redacted>\""));
        assert_eq!(*lock(&recorded.streamed), vec![chunk.to_string()]);
        assert_eq!(lock(&stdout).text(), chunk);
    }

    /// A token object cut by a read waits for its LF and reaches the log whole and redacted, while the
    /// other pipe's line is written at once and the stream and the window get each read raw (quick 261205-8rk).
    #[test]
    fn a_gog_token_object_cut_across_two_reads_reaches_the_log_redacted() {
        let recorded = Arc::new(Recorded::default());
        let stdout = Arc::new(Mutex::new(ByteWindow::new()));
        let stderr = Arc::new(Mutex::new(ByteWindow::new()));
        let mut sink = chunk_callback(
            one_runner_writer(),
            Some(LogSanitizer::GogAuth),
            recorded.clone(),
            recorded.clone(),
            stdout.clone(),
            stderr,
        );
        let reads = [
            (Pipe::Stdout, "{\"access_token\":\"at-syn"),
            (Pipe::Stderr, "warming up\n"),
            (Pipe::Stdout, "th\",\"user_id\":\"u-synth\"}\n"),
        ];
        for (pipe, text) in reads {
            sink(pipe, text);
        }
        drop(sink);

        let written = lock(&recorded.written).clone();
        assert_eq!(
            written,
            vec![
                "warming up\n".to_string(),
                "{\"access_token\":\"<redacted>\",\"user_id\":\"<redacted>\"}\n".to_string(),
            ]
        );
        for entry in &written {
            assert!(!entry.is_empty());
            assert!(
                !entry.contains("at-syn") && !entry.contains("u-synth"),
                "the log got {entry:?}"
            );
        }
        assert_eq!(
            *lock(&recorded.streamed),
            reads.map(|(_, text)| text.to_string()).to_vec()
        );
        assert_eq!(
            lock(&stdout).text(),
            "{\"access_token\":\"at-synth\",\"user_id\":\"u-synth\"}\n"
        );
    }

    /// A read that is wholly held writes nothing (no empty entry, so no rotation is claimed for it), and
    /// what each pipe still holds is written when the sink is dropped, stdout's before stderr's.
    #[test]
    fn a_held_tail_reaches_the_log_when_the_sink_is_dropped() {
        let recorded = Arc::new(Recorded::default());
        let mut sink = chunk_callback(
            one_runner_writer(),
            Some(LogSanitizer::GogAuth),
            recorded.clone(),
            recorded.clone(),
            Arc::new(Mutex::new(ByteWindow::new())),
            Arc::new(Mutex::new(ByteWindow::new())),
        );
        sink(Pipe::Stdout, "{\"refresh_token\":\"r-synth\"}\nDone");
        assert_eq!(
            *lock(&recorded.written),
            vec!["{\"refresh_token\":\"<redacted>\"}\n".to_string()]
        );
        sink(Pipe::Stderr, "still going");
        assert_eq!(lock(&recorded.written).len(), 1);
        drop(sink);
        assert_eq!(
            *lock(&recorded.written),
            vec![
                "{\"refresh_token\":\"<redacted>\"}\n".to_string(),
                "Done".to_string(),
                "still going".to_string(),
            ]
        );
    }

    /// A pretty-printed token object after a preamble line does not parse whole, so its token values are
    /// redacted by key: in one read, cut across two, and truncated at the end of the stream.
    #[test]
    fn a_pretty_printed_token_object_after_a_preamble_reaches_the_log_redacted() {
        let written = |reads: &[(Pipe, &str)]| {
            let recorded = Arc::new(Recorded::default());
            let mut sink = chunk_callback(
                one_runner_writer(),
                Some(LogSanitizer::GogAuth),
                recorded.clone(),
                recorded.clone(),
                Arc::new(Mutex::new(ByteWindow::new())),
                Arc::new(Mutex::new(ByteWindow::new())),
            );
            for (pipe, text) in reads {
                sink(*pipe, text);
            }
            drop(sink);
            let written = lock(&recorded.written).clone();
            for entry in &written {
                assert!(!entry.is_empty());
                assert!(!entry.contains("-syn"), "the log got {entry:?}");
            }
            written
        };

        assert_eq!(
            written(&[(
                Pipe::Stdout,
                "Logging in...\n{\n  \"refresh_token\": \"r-synth\",\n  \"expires_in\": 3600\n}\n"
            )]),
            vec![
                "Logging in...\n{\n  \"refresh_token\": \"<redacted>\",\n  \"expires_in\": 3600\n}\n"
                    .to_string()
            ]
        );
        assert_eq!(
            written(&[
                (
                    Pipe::Stdout,
                    "Logging in...\n{\n  \"access_token\": \"a-syn"
                ),
                (Pipe::Stdout, "th\",\n  \"user_id\": 12345\n}\n"),
            ])
            .concat(),
            "Logging in...\n{\n  \"access_token\": \"<redacted>\",\n  \"user_id\": \"<redacted>\"\n}\n"
        );
        assert_eq!(
            written(&[(Pipe::Stderr, "{\"session_id\":\"s-syn")]),
            vec!["{\"session_id\":\"<redacted>\"".to_string()]
        );
    }

    /// The result trims each stream's joined text once, so a token cut across two reads keeps its space.
    #[test]
    fn a_token_cut_across_two_reads_keeps_its_space_in_each_streams_text() {
        let recorded = Arc::new(Recorded::default());
        let stdout = Arc::new(Mutex::new(ByteWindow::new()));
        let stderr = Arc::new(Mutex::new(ByteWindow::new()));
        let mut sink = chunk_callback(
            one_runner_writer(),
            None,
            recorded.clone(),
            recorded,
            stdout.clone(),
            stderr.clone(),
        );
        sink(Pipe::Stdout, "Alpha ");
        sink(Pipe::Stderr, "err ");
        sink(Pipe::Stdout, "Game");
        sink(Pipe::Stderr, "tail\n");
        assert_eq!(lock(&stdout).trimmed_text(), "Alpha Game");
        assert_eq!(lock(&stderr).trimmed_text(), "err tail");
        // The window holds the streams as written, with nothing between the reads.
        assert_eq!(lock(&stderr).text(), "err tail\n");
    }

    /// The result goes back to the sidecar as one JSON line on `launch_runner_call`, an unbounded channel
    /// (`UNBOUNDED_RUST_CHANNELS` in `sidecarRpc.ts`); a line over its `MAX_LINE_LENGTH` (10 MiB) is dropped
    /// with no answer. serde_json writes a control byte as six characters.
    #[test]
    fn two_full_windows_of_control_bytes_fit_one_sidecar_reply() {
        const MAX_LINE_LENGTH: usize = 10 * 1024 * 1024;
        let reply = |bytes: usize| {
            let result = ExecResult {
                stdout: "\u{1b}".repeat(bytes),
                stderr: "\u{1b}".repeat(bytes),
                full_command: "c".repeat(4096),
                error: None,
                abort: None,
            };
            serde_json::to_string(&result).unwrap().len()
        };
        assert!(reply(WINDOW_BYTES) < MAX_LINE_LENGTH);
        // The old window of 50 reads of 64 KiB per stream did not.
        assert!(reply(50 * RUNNER_READ_CHUNK) > MAX_LINE_LENGTH);
    }

    #[test]
    fn a_call_that_names_no_sanitizer_writes_the_chunk_as_it_came() {
        let recorded = Arc::new(Recorded::default());
        let mut sink = chunk_callback(
            one_runner_writer(),
            None,
            recorded.clone(),
            recorded.clone(),
            Arc::new(Mutex::new(ByteWindow::new())),
            Arc::new(Mutex::new(ByteWindow::new())),
        );
        sink(Pipe::Stderr, "token=SECRET");
        assert_eq!(*lock(&recorded.written), vec!["token=SECRET".to_string()]);
    }

    #[test]
    fn a_sanitizer_is_read_from_the_wire_and_an_unknown_one_is_refused() {
        let args: RunnerCallArgs = serde_json::from_str(
            r#"{"commandParts":["x"],"runner":{"name":"gog","bin":"b","logPrefix":"Gog"},
                "logSanitizer":"nileAuth"}"#,
        )
        .expect("named");
        assert_eq!(args.log_sanitizer, Some(LogSanitizer::NileAuth));
        let bad: Result<RunnerCallArgs, _> = serde_json::from_str(
            r#"{"commandParts":["x"],"runner":{"name":"gog","bin":"b","logPrefix":"Gog"},
                "logSanitizer":"maskSecret"}"#,
        );
        assert!(bad.is_err());
    }

    #[test]
    fn an_exec_result_leaves_out_absent_keys() {
        let ok = ExecResult {
            stdout: "o".into(),
            stderr: "e".into(),
            full_command: "c".into(),
            error: None,
            abort: None,
        };
        assert_eq!(
            serde_json::to_value(ok).unwrap(),
            serde_json::json!({"stdout":"o","stderr":"e","fullCommand":"c"})
        );
    }

    /// A made-up Epic account id: 32 hex digits.
    const PLANTED_ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn a_save_path_is_in_neither_general_log_form_nor_the_full_form() {
        let saves = [
            format!("C:\\Users\\Planted\\Saved Games\\{PLANTED_ID}"),
            format!("/home/planted/saves/{PLANTED_ID}/"),
            format!("C:/Users/Planted/Saves/{PLANTED_ID}/slot1"),
        ];
        for save in &saves {
            let spaced = [
                "sync-saves",
                "App",
                "--skip-upload",
                "--save-path",
                save,
                "-y",
            ];
            let equals = format!("--save-path={save}");
            let joined = ["sync-saves", "App", "--skip-upload", &equals, "-y"];
            for (argv, want) in [
                (&spaced[..], "--save-path <redacted>"),
                (&joined[..], "--save-path=<redacted>"),
            ] {
                let plain = general_log_command(
                    &parts(argv),
                    RUNNER,
                    false,
                    &[],
                    &own_env(),
                    "/home/planted",
                );
                assert_eq!(
                    plain,
                    format!("legendary sync-saves App --skip-upload {want} -y")
                );
                let wrapped = general_log_command(
                    &parts(argv),
                    RUNNER,
                    true,
                    &[],
                    &own_env(),
                    "/home/planted",
                );
                let command = powershell_command("C:\\Tools\\legendary.exe", &parts(argv));
                let full =
                    get_runner_call_without_credentials(&command, &[], &own_env(), "powershell");
                let plain_full =
                    get_runner_call_without_credentials(&parts(argv), &[], &own_env(), RUNNER);
                for got in [&wrapped, &full, &plain_full] {
                    assert!(got.contains("<redacted>"), "{got}");
                    for kept in ["sync-saves", "App", "--skip-upload", "--save-path", "-y"] {
                        assert!(got.contains(kept), "{kept} missing: {got}");
                    }
                }
                for got in [plain, wrapped, full, plain_full] {
                    assert!(!got.contains(PLANTED_ID), "{got}");
                    assert!(!got.contains("slot1"), "{got}");
                }
            }
        }
    }

    #[test]
    fn the_home_folder_is_written_as_a_tilde_in_every_separator_and_case() {
        let windows = [
            "C:\\Users\\Planted",
            "C:/Users/Planted",
            "C:\\Users/Planted\\",
            "C:\\\\Users\\\\Planted",
            "c:\\USERS\\PLANTED",
        ];
        let posix = [
            "/Users/planted",
            "/Users/planted/",
            "//Users//planted",
            "/USERS/PLANTED",
        ];
        for (home, forms) in [
            ("C:\\Users\\Planted", &windows[..]),
            ("/Users/planted", &posix[..]),
        ] {
            for form in forms {
                let keyed = format!("--key={form}");
                let argv = ["install", "App", "--base-path", form, &keyed];
                for powershell in [false, true] {
                    let got = general_log_command(
                        &parts(&argv),
                        RUNNER,
                        powershell,
                        &[],
                        &own_env(),
                        home,
                    );
                    assert!(
                        !got.to_lowercase().contains("planted"),
                        "{form} ({powershell}): {got}"
                    );
                    assert!(got.contains("--key=~"), "{form} ({powershell}): {got}");
                }
                assert_eq!(
                    general_log_command(&parts(&argv), RUNNER, false, &[], &own_env(), home),
                    "legendary install App --base-path ~ --key=~",
                    "{form}"
                );
            }
        }
    }

    #[test]
    fn a_folder_below_the_home_and_a_word_that_is_no_path_stay() {
        let home = "C:\\Users\\Planted";
        let got = general_log_command(
            &parts(&["install", "C:/Users/Planted/Games/App", "/S", "Planted"]),
            RUNNER,
            false,
            &[],
            &own_env(),
            home,
        );
        assert_eq!(got, "legendary install App /S Planted");
        // A home with fewer than two segments names no folder to hide.
        for home in ["", "/", "/planted"] {
            let got = general_log_command(
                &parts(&["install", "/Users/planted"]),
                RUNNER,
                false,
                &[],
                &own_env(),
                home,
            );
            assert_eq!(got, "legendary install planted", "home {home:?}");
        }
    }
}
