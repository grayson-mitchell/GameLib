//! The Windows post-install of an Amazon game (92.2-18, D-12, D-13, D-17): the port of `nile/windowsPostInstall.ts`
//! (quick 261203-a4o and 261203-nwx).
//!
//! The actions come from the installed game's own `fuel.json` (`PostInstall`), so every value goes through a single-quoted
//! PowerShell literal and none of them can run as PowerShell (T-92.2-40). One `powershell.exe` per action starts the program,
//! waits for the program (not for what it leaves behind) and reports one of three outcomes: the exit code on a marker line, no
//! process to wait for, or a failure on stderr with exit 1. The recorded argv, markers, valid returns, wait and retry are
//! pinned by `golden/setup` (`tests/golden_setup.rs`).
//!
//! **Where each function is in `windowsPostInstall.ts`:**
//!
//! | here | TS |
//! |---|---|
//! | [`post_install_powershell_args`] | `postInstallPowerShellArgs` |
//! | [`parse_post_install_result`] | `parsePostInstallResult` |
//! | [`post_install_action_worked`] | `postInstallActionWorked` |
//! | [`run_post_install_actions`] | `runPostInstallActions` |
//! | [`run_post_install_actions_with_retry`] | `runPostInstallActionsWithRetry` |
//!
//! **Seams.** The child is started through [`PostInstallSpawn`]; the production [`SpawnAsyncPostInstall`] is
//! `gamelib_launch`'s `spawn_async` (a `SpawnClass::Helper` that holds its own shutdown registrant and is ended by the
//! token), never a spawn of this crate's own. A spawn that cannot start is the fixed [`PostInstallError::Spawn`], never the
//! OS's text. The file test the argv builder takes is injected, so a table replays on any host.
//!
//! **`path.win32.resolve`.** The TS resolved the command against the game folder with `win32.resolve` and asked the disk
//! whether the result is a file. [`win32_resolve`] is that function over two paths, in plain string work (so a golden recorded
//! on one host replays on every host). It adds no working directory: a folder that is not absolute only ever reaches it in a
//! test, never from an installed game.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner;
use gamelib_launch::runner::spawn_async::{spawn_async, SpawnAsyncArgs};
use gamelib_launch::runner::stream::NullSink;
use gamelib_log::format::is_js_space;
use gamelib_log::Level;
use gamelib_store::json::Json;

use crate::ctx::NileCtx;
use crate::library::log;

/// The stdout line that carries the program's exit code, followed by the code.
pub const POST_INSTALL_EXIT_MARKER: &str = "GAMELIB-POSTINSTALL-EXIT:";
/// The stdout line written when `Start-Process` returned no process to wait for.
pub const POST_INSTALL_NONE_MARKER: &str = "GAMELIB-POSTINSTALL-NONE";

/// The exit codes that count as success when an action lists no integer `ValidReturns`: Windows Installer's success, already
/// installed, restart started and restart required.
pub const DEFAULT_VALID_RETURNS: [i64; 4] = [0, 1638, 1641, 3010];

/// The longest a logged failure reason is (`firstLine(reason).slice(0, 300)`).
const REASON_LIMIT: usize = 300;

/// One `fuel.json` `PostInstall` entry.
#[derive(Debug, Clone, PartialEq)]
pub struct PostInstallAction {
    /// `Command`, as the publisher wrote it.
    pub command: String,
    /// `Args`: the strings of the list (none when it is absent).
    pub args: Vec<String>,
    /// `HideWindow === true`.
    pub hide_window: bool,
    /// `ValidReturns`, whatever the file held (it is judged by [`post_install_action_worked`]).
    pub valid_returns: Option<Json>,
}

/// JS `String(value)` of a JSON value a publisher put where a string belongs.
fn js_text(value: &Json) -> String {
    match value {
        Json::Str(text) => text.clone(),
        Json::Null => "null".to_string(),
        Json::Bool(flag) => flag.to_string(),
        Json::Num(number) => number.to_js_text(),
        Json::Arr(_) | Json::Obj(_) => {
            String::from_utf8_lossy(&gamelib_store::json::to_compact_bytes(value)).into_owned()
        }
    }
}

impl PostInstallAction {
    /// The action an entry of `PostInstall` describes. A value that is not a string is read as JavaScript would print it.
    pub fn from_json(entry: &Json) -> PostInstallAction {
        let command = entry.get("Command").map(js_text).unwrap_or_default();
        let args = entry
            .get("Args")
            .and_then(Json::as_array)
            .map(|list| list.iter().map(js_text).collect())
            .unwrap_or_default();
        PostInstallAction {
            command,
            args,
            hide_window: matches!(entry.get("HideWindow"), Some(Json::Bool(true))),
            valid_returns: entry.get("ValidReturns").cloned(),
        }
    }

    /// `[Command, ...Args].join(' ')`.
    pub fn display(&self) -> String {
        std::iter::once(self.command.as_str())
            .chain(self.args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// What one post-install program did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PostInstallResult {
    /// The program ran and exited with this code.
    Exited(i64),
    /// `Start-Process` returned no process to wait for.
    NotWaited,
    /// The program did not start, or the run gave no usable answer.
    Failed(String),
}

/// What a post-install can fail with. A fixed category: the OS's text can name a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostInstallError {
    /// `powershell` could not be started (the TS let the rejection propagate, so no question is asked either).
    Spawn,
}

impl std::fmt::Display for PostInstallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("post-install-spawn-failed")
    }
}

impl std::error::Error for PostInstallError {}

/// What `powershell` answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnOutput {
    /// The exit code; `None` after a timeout, an abort or a signal.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// The answer of a user to "Try again / Install anyway / Cancel".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryAnswer {
    Retry,
    Keep,
    Cancel,
}

/// What a whole run of the actions came to (`runPostInstallActionsWithRetry`'s answer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryRun {
    pub blocking_failures: usize,
    pub accepted_failures: usize,
    pub attempts: usize,
}

pub type SpawnFuture<'a> =
    Pin<Box<dyn Future<Output = Result<SpawnOutput, PostInstallError>> + Send + 'a>>;

/// Starts `powershell` with an argv in a working directory (`windowsHide`) and answers its result.
pub trait PostInstallSpawn: Send + Sync {
    fn spawn<'a>(&'a self, argv: Vec<String>, cwd: String) -> SpawnFuture<'a>;
}

/// The production [`PostInstallSpawn`]: `gamelib_launch`'s `spawn_async`.
pub struct SpawnAsyncPostInstall {
    launch: Arc<LaunchCtx>,
}

impl SpawnAsyncPostInstall {
    pub fn new(launch: Arc<LaunchCtx>) -> SpawnAsyncPostInstall {
        SpawnAsyncPostInstall { launch }
    }
}

impl PostInstallSpawn for SpawnAsyncPostInstall {
    fn spawn<'a>(&'a self, argv: Vec<String>, cwd: String) -> SpawnFuture<'a> {
        Box::pin(async move {
            let args = SpawnAsyncArgs {
                stream_id: String::new(),
                command: "powershell".to_string(),
                args: argv,
                cwd: Some(cwd),
                env: None,
                timeout_ms: None,
                windows_hide: true,
                observe: false,
            };
            // The text of a start failure is the OS's and can name a path: a fixed category instead.
            spawn_async(&self.launch, args, Arc::new(NullSink))
                .await
                .map(|result| SpawnOutput {
                    code: result.code,
                    stdout: result.stdout,
                    stderr: result.stderr,
                })
                .map_err(|_| PostInstallError::Spawn)
        })
    }
}

// ---------------------------------------------------------------------------------------------------------
// PowerShell quoting (powershellLiteral.ts)
// ---------------------------------------------------------------------------------------------------------

/// `toPowerShellPathLiteral`: a single-quoted literal for a path handed to a wildcard-resolving parameter (backtick, `[` and
/// `]` are backtick-escaped first).
pub fn path_literal(path: &str) -> String {
    let mut escaped = String::with_capacity(path.len() + 2);
    for c in path.chars() {
        if matches!(c, '`' | '[' | ']') {
            escaped.push('`');
        }
        escaped.push(c);
    }
    call_runner::powershell_literal(&escaped)
}

/// `toWindowsArgument`: one argv element quoted by the MSVCRT / CommandLineToArgvW rules (libuv's `quote_cmd_arg`): wrapped in
/// double quotes only when empty or holding JS `\s` or a `"`, each embedded quote backslash-escaped, and the backslashes that
/// precede a quote, or the closing quote, doubled.
pub fn windows_argument(arg: &str) -> String {
    if arg.is_empty() {
        return "\"\"".to_string();
    }
    if !arg.chars().any(|c| is_js_space(c) || c == '"') {
        return arg.to_string();
    }
    let mut word = String::with_capacity(arg.len() + 2);
    word.push('"');
    let mut backslashes = 0usize;
    for c in arg.chars() {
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

/// `toStartProcessArgumentList`: the `-ArgumentList` value, every argument Windows-quoted and then a literal.
pub fn start_process_argument_list(args: &[String]) -> String {
    args.iter()
        .map(|arg| call_runner::powershell_literal(&windows_argument(arg)))
        .collect::<Vec<_>>()
        .join(",")
}

/// `powershellCommandArgs`: the `powershell.exe` argv that runs one statement.
fn powershell_command_args(statement: &str) -> Vec<String> {
    ["-NoProfile", "-NonInteractive", "-Command", statement]
        .iter()
        .map(|word| (*word).to_string())
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// path.win32.resolve
// ---------------------------------------------------------------------------------------------------------

/// A path split the way `path.win32` reads it: the device (`C:` or `\\server\share`), whether it is rooted, and the rest.
fn win32_parts(path: &str) -> (String, bool, String) {
    let text = path.replace('/', "\\");
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return (String::new(), false, String::new());
    }
    if chars[0] == '\\' {
        // `\\server\share\rest`: a UNC device needs both names.
        if chars.len() > 1 && chars[1] == '\\' {
            let rest: String = chars[2..].iter().collect();
            let mut parts = rest.splitn(3, '\\');
            let server = parts.next().unwrap_or("");
            let share = parts.next().unwrap_or("");
            if !server.is_empty() && !share.is_empty() {
                let tail = parts.next().unwrap_or("").to_string();
                return (format!("\\\\{server}\\{share}"), true, tail);
            }
        }
        return (String::new(), true, chars[1..].iter().collect());
    }
    if chars.len() > 1 && chars[0].is_ascii_alphabetic() && chars[1] == ':' {
        let device: String = chars[..2].iter().collect();
        if chars.len() > 2 && chars[2] == '\\' {
            return (device, true, chars[3..].iter().collect());
        }
        return (device, false, chars[2..].iter().collect());
    }
    (String::new(), false, text)
}

/// `normalizeString`: `.` and empty segments go, `..` takes the segment before it (above the root only when allowed).
fn win32_normalize(tail: &str, allow_above_root: bool) -> String {
    let mut out: Vec<&str> = Vec::new();
    for segment in tail.split('\\') {
        match segment {
            "" | "." => {}
            ".." => {
                if out.last().is_some_and(|last| *last != "..") {
                    out.pop();
                } else if allow_above_root {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    out.join("\\")
}

/// `path.win32.resolve(base, command)`: `command` against `base`, right to left until a path is absolute.
pub fn win32_resolve(base: &str, command: &str) -> String {
    let mut device = String::new();
    let mut tail = String::new();
    let mut absolute = false;
    for path in [command, base] {
        let (path_device, rooted, path_tail) = win32_parts(path);
        if !path_device.is_empty()
            && !device.is_empty()
            && path_device.to_lowercase() != device.to_lowercase()
        {
            continue;
        }
        if device.is_empty() && !path_device.is_empty() {
            device = path_device;
        }
        if !absolute {
            tail = format!("{path_tail}\\{tail}");
            absolute = rooted;
        }
        if absolute && !device.is_empty() {
            break;
        }
    }
    let tail = win32_normalize(&tail, !absolute);
    if absolute {
        format!("{device}\\{tail}")
    } else if device.is_empty() && tail.is_empty() {
        ".".to_string()
    } else {
        format!("{device}{tail}")
    }
}

// ---------------------------------------------------------------------------------------------------------
// The argv and the result
// ---------------------------------------------------------------------------------------------------------

/// The `-FilePath` literal. A command that is a file in the game folder is used by its absolute path, as a path literal (PATH is
/// searched before the game folder for a bare name, and a relative path with backtick-escaped brackets is not found; both
/// measured 2026-12-03). Any other command goes to `Start-Process` as written. It must be a file, not a mere existing path: an
/// empty command resolves to the game folder itself, which `Start-Process` would open in Explorer.
fn file_path_literal(command: &str, game_folder: &str, is_file: &dyn Fn(&str) -> bool) -> String {
    if !command.is_empty() {
        let resolved = win32_resolve(game_folder, command);
        if is_file(&resolved) {
            return path_literal(&resolved);
        }
    }
    call_runner::powershell_literal(command)
}

/// The `powershell.exe` argv that starts one post-install action from the game folder, waits for the program (not for what it
/// leaves behind) and reports one outcome. `is_file` is the disk question; `hidden` adds `-WindowStyle Hidden`.
pub fn post_install_powershell_args(
    command: &str,
    args: &[String],
    game_folder: &str,
    is_file: &(dyn Fn(&str) -> bool + Sync),
    hidden: bool,
) -> Vec<String> {
    let mut start = format!(
        "Start-Process -FilePath {}",
        file_path_literal(command, game_folder, is_file)
    );
    if !args.is_empty() {
        start.push_str(" -ArgumentList ");
        start.push_str(&start_process_argument_list(args));
    }
    start.push_str(" -WorkingDirectory ");
    start.push_str(&path_literal(game_folder));
    start.push_str(" -PassThru");
    if hidden {
        start.push_str(" -WindowStyle Hidden");
    }
    let exit_marker = call_runner::powershell_literal(POST_INSTALL_EXIT_MARKER);
    let none_marker = call_runner::powershell_literal(POST_INSTALL_NONE_MARKER);
    let statement = format!(
        "$ErrorActionPreference = 'Stop'; try {{ $p = {start}; \
         if ($null -eq $p) {{ Write-Output {none_marker} }} \
         else {{ $null = $p.Handle; $p.WaitForExit(); Write-Output ({exit_marker} + $p.ExitCode) }} }} \
         catch {{ [Console]::Error.WriteLine($_.Exception.Message); exit 1 }}"
    );
    powershell_command_args(&statement)
}

/// `text.split(/\r?\n/)`.
fn lines_of(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
}

/// The first non-empty trimmed line of `text` (`firstLine`).
fn first_line(text: &str) -> String {
    lines_of(text)
        .map(|line| line.trim_matches(is_js_space))
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .to_string()
}

/// `/^-?\d+$/`.
fn is_integer_text(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
}

/// Reads the statement's outcome from `powershell.exe`'s result. A marker counts only when `powershell.exe` exited 0; a missing
/// or malformed marker is a failure, never a success.
pub fn parse_post_install_result(
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
) -> PostInstallResult {
    let Some(code) = code else {
        return PostInstallResult::Failed(
            "powershell.exe did not exit (killed or timed out)".to_string(),
        );
    };
    if code != 0 {
        let reason = first_line(stderr);
        return PostInstallResult::Failed(if reason.is_empty() {
            format!("powershell.exe exited {code}")
        } else {
            reason
        });
    }
    let last = lines_of(stdout)
        .map(|line| line.trim_matches(is_js_space))
        .filter(|line| {
            *line == POST_INSTALL_NONE_MARKER || line.starts_with(POST_INSTALL_EXIT_MARKER)
        })
        .last();
    match last {
        Some(POST_INSTALL_NONE_MARKER) => PostInstallResult::NotWaited,
        Some(line) => {
            let text = &line[POST_INSTALL_EXIT_MARKER.len()..];
            match text.parse::<i64>() {
                Ok(exit_code) if is_integer_text(text) => PostInstallResult::Exited(exit_code),
                _ => PostInstallResult::Failed("no result reported".to_string()),
            }
        }
        None => PostInstallResult::Failed("no result reported".to_string()),
    }
}

/// The exit codes an action's `ValidReturns` allows: its integers, or the defaults when it has none.
fn valid_returns_for(valid_returns: Option<&Json>) -> Vec<i64> {
    let listed: Vec<i64> = valid_returns
        .and_then(Json::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|value| match value {
                    Json::Num(_) => value
                        .as_f64()
                        .filter(|n| n.is_finite() && n.fract() == 0.0)
                        .map(|n| n as i64),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    if listed.is_empty() {
        DEFAULT_VALID_RETURNS.to_vec()
    } else {
        listed
    }
}

/// Whether an action worked. A program that did not start fails whatever `ValidReturns` lists; one with no process to wait for
/// cannot be judged and is not counted as a failure.
pub fn post_install_action_worked(
    result: &PostInstallResult,
    valid_returns: Option<&Json>,
) -> bool {
    match result {
        PostInstallResult::Failed(_) => false,
        PostInstallResult::NotWaited => true,
        PostInstallResult::Exited(code) => valid_returns_for(valid_returns).contains(code),
    }
}

/// Whether an exit off Windows is one of an action's valid returns. There the program runs under Wine and its exit reaches
/// GameLib as a POSIX wait status, which carries only the low 8 bits of the Windows exit code (3010, 1638 and 1641 arrive as
/// 194, 102 and 105), so each valid return is compared by its low 8 bits. The cost is that a failing code whose low 8 bits
/// equal a valid one's (256 against 0) counts as done, which nothing off Windows can tell apart (WR-27). Windows compares full
/// codes ([`post_install_action_worked`]).
pub fn posix_exit_worked(code: i32, valid_returns: Option<&Json>) -> bool {
    let low = i64::from(code) & 0xff;
    valid_returns_for(valid_returns)
        .iter()
        .any(|value| value & 0xff == low)
}

// ---------------------------------------------------------------------------------------------------------
// Running the actions
// ---------------------------------------------------------------------------------------------------------

/// Whether `path` is a file on the disk (the production file test).
pub fn is_file_on_disk(path: &str) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_file())
}

/// Runs the actions one after another from the game folder, waiting for each program, and answers the indexes of the ones that
/// failed, in order. No failure skips a later action. A spawn that cannot start is an error (the TS did not catch it).
pub async fn run_post_install_actions(
    ctx: &NileCtx,
    spawn: &dyn PostInstallSpawn,
    actions: &[&PostInstallAction],
    game_folder: &str,
    is_file: &(dyn Fn(&str) -> bool + Sync),
) -> Result<Vec<usize>, PostInstallError> {
    let mut failed = Vec::new();
    for (at, action) in actions.iter().enumerate() {
        let argv = post_install_powershell_args(
            &action.command,
            &action.args,
            game_folder,
            is_file,
            action.hide_window,
        );
        log(
            ctx,
            Level::Info,
            &format!("Setup: Executing {}", argv.join(" ")),
        );
        let output = spawn.spawn(argv, game_folder.to_string()).await?;
        let result = parse_post_install_result(output.code, &output.stdout, &output.stderr);
        let worked = post_install_action_worked(&result, action.valid_returns.as_ref());
        match &result {
            PostInstallResult::Exited(code) => {
                if worked {
                    log(
                        ctx,
                        Level::Info,
                        &format!("Setup: {} exited {code}", action.command),
                    );
                } else {
                    let allowed = valid_returns_for(action.valid_returns.as_ref())
                        .iter()
                        .map(i64::to_string)
                        .collect::<Vec<_>>()
                        .join(", ");
                    log(
                        ctx,
                        Level::Warning,
                        &format!(
                            "Setup: {} exited {code}, which is not one of [{allowed}]",
                            action.command
                        ),
                    );
                }
            }
            PostInstallResult::Failed(reason) => {
                let shown: String = first_line(reason).chars().take(REASON_LIMIT).collect();
                log(
                    ctx,
                    Level::Warning,
                    &format!("Setup: {} did not run: {shown}", action.command),
                );
            }
            PostInstallResult::NotWaited => log(
                ctx,
                Level::Warning,
                &format!(
                    "Setup: {} started no process to wait for, so its result is unknown",
                    action.command
                ),
            ),
        }
        if !worked {
            failed.push(at);
        }
    }
    Ok(failed)
}

/// Runs the actions, and while any failed asks Try again / Install anyway / Cancel (quick 261203-nwx). Try again runs only the
/// failed actions again, in their order: the same action objects, so each argv is rebuilt from identical input and comes out
/// byte-identical. Install anyway keeps the game, with the failures left counted as accepted; Cancel reports them as blocking.
/// The loop is bounded only by the user's answers, as GOG's is, and by the shutdown (D-17): once the token is cancelled nothing
/// is run again. A spawn that cannot start propagates and asks nothing. The question is injected, so this file holds no UI.
pub async fn run_post_install_actions_with_retry<F, Fut>(
    ctx: &NileCtx,
    spawn: &dyn PostInstallSpawn,
    actions: &[PostInstallAction],
    game_folder: &str,
    is_file: &(dyn Fn(&str) -> bool + Sync),
    mut ask_retry: F,
) -> Result<RetryRun, PostInstallError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = RetryAnswer>,
{
    if actions.is_empty() {
        return Ok(RetryRun {
            blocking_failures: 0,
            accepted_failures: 0,
            attempts: 0,
        });
    }
    let mut pending: Vec<&PostInstallAction> = actions.iter().collect();
    let mut attempts = 0;
    loop {
        let failed = run_post_install_actions(ctx, spawn, &pending, game_folder, is_file).await?;
        attempts += 1;
        if failed.is_empty() {
            return Ok(RetryRun {
                blocking_failures: 0,
                accepted_failures: 0,
                attempts,
            });
        }
        log(
            ctx,
            Level::Warning,
            &format!(
                "Setup: {} post-install program(s) did not finish, asking whether to retry",
                failed.len()
            ),
        );
        let answer = ask_retry().await;
        let answer = if ctx.shutdown().token().is_cancelled() {
            RetryAnswer::Cancel
        } else {
            answer
        };
        match answer {
            RetryAnswer::Retry => {
                pending = failed.iter().map(|at| pending[*at]).collect();
            }
            RetryAnswer::Keep => {
                log(
                    ctx,
                    Level::Warning,
                    &format!(
                        "Setup: the user chose to install anyway, accepting {} failed post-install program(s)",
                        failed.len()
                    ),
                );
                return Ok(RetryRun {
                    blocking_failures: 0,
                    accepted_failures: failed.len(),
                    attempts,
                });
            }
            RetryAnswer::Cancel => {
                return Ok(RetryRun {
                    blocking_failures: failed.len(),
                    accepted_failures: 0,
                    attempts,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win32_resolve_reads_a_relative_command_against_the_folder() {
        assert_eq!(
            win32_resolve("C:\\Games\\Some Game", "redist/tool.exe"),
            "C:\\Games\\Some Game\\redist\\tool.exe"
        );
        assert_eq!(
            win32_resolve("C:\\Games\\Some Game", "D:\\Other\\tool.exe"),
            "D:\\Other\\tool.exe"
        );
        assert_eq!(
            win32_resolve("C:\\Games\\Some Game", "..\\up\\tool.exe"),
            "C:\\Games\\up\\tool.exe"
        );
    }

    #[test]
    fn a_marker_counts_only_when_powershell_exited_zero() {
        assert_eq!(
            parse_post_install_result(Some(0), &format!("{POST_INSTALL_EXIT_MARKER}5\r\n"), ""),
            PostInstallResult::Exited(5)
        );
        assert!(matches!(
            parse_post_install_result(Some(2), &format!("{POST_INSTALL_EXIT_MARKER}0"), ""),
            PostInstallResult::Failed(_)
        ));
        assert!(matches!(
            parse_post_install_result(Some(0), &format!("{POST_INSTALL_EXIT_MARKER}1.5"), ""),
            PostInstallResult::Failed(_)
        ));
    }

    #[test]
    fn a_posix_exit_is_judged_against_the_defaults_by_its_low_8_bits() {
        // 3010, 1638 and 1641 reach GameLib as 194, 102 and 105.
        for code in [0, 194, 102, 105] {
            assert!(posix_exit_worked(code, None), "{code}");
        }
        for code in [1, 3] {
            assert!(!posix_exit_worked(code, None), "{code}");
        }
    }

    #[test]
    fn a_posix_exit_is_judged_against_listed_returns_by_their_low_8_bits() {
        let listed = |values: serde_json::Value| Json::from(values);
        let two = listed(serde_json::json!([0, 2]));
        assert!(posix_exit_worked(2, Some(&two)));
        assert!(!posix_exit_worked(1, Some(&two)));
        let wide = listed(serde_json::json!([259]));
        assert!(posix_exit_worked(3, Some(&wide)));
        assert!(!posix_exit_worked(0, Some(&wide)));
        // POSIX `exit(-1)` is 255.
        let negative = listed(serde_json::json!([-1]));
        assert!(posix_exit_worked(255, Some(&negative)));
        assert!(!posix_exit_worked(1, Some(&negative)));
    }
}
