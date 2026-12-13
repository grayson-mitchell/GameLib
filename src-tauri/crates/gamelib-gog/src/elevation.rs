//! Elevated Windows launches for GOG (92-16, D-13, D-17): the port of `windowsElevation.ts` (quick 261120-uzn) and
//! the builders it takes from `powershellLiteral.ts`.
//!
//! Every value that reaches an elevated PowerShell statement is a single-quoted literal, so no install path, GOG
//! supplied version name, language or product id can run as PowerShell code (T-92-77). There is **one** single-quote
//! escaper in the code base, `gamelib_launch`'s `call_runner::powershell_literal` (92-04's owed line); this module
//! calls it and defines no second one. What it adds is what the TS builders add over it:
//!
//! - [`path_literal`] (`toPowerShellPathLiteral`): backtick, `[` and `]` are backtick-escaped first, because
//!   Start-Process resolves `-FilePath` and `-WorkingDirectory` as wildcard paths;
//! - [`windows_argument`] (`toWindowsArgument`): an argument is wrapped in double quotes only when it is empty (`""`)
//!   or holds JS `\s` or a `"`, with the MSVCRT backslash rule. This is **not** `call_runner`'s always-wrapping
//!   private function; JS `\s` is [`is_js_space`], the complement of the progress parser's `NON_SPACE` class, never
//!   `char::is_whitespace` (which counts U+0085 and not U+FEFF);
//! - [`batch_statement`]: the steps as unelevated statements joined by `\n`, UTF-16LE, base64, run by one hidden
//!   `powershell.exe -EncodedCommand`, so several steps share one UAC prompt.
//!
//! **Lengths are UTF-16 units**, as JavaScript's `string.length` counts them: a 30 000 unit batch is one prompt
//! whatever its UTF-8 size, and 30 004 units fall back to one prompt per step. The TS counted the *statement*, not
//! the script ([`MAX_BATCH_STATEMENT_CHARS`]).
//!
//! **Seams.** The process is started through [`ElevatedSpawn`] (the production [`SpawnAsyncElevation`] is
//! `gamelib_launch`'s `spawn_async`, a Helper holding its own registrant and ended by the shutdown token, D-17), so
//! a test records the argv. A spawn that cannot start is the fixed [`ElevationError::Spawn`], never the OS's text
//! (T-92-81). The log lines are the TS's, on the `Gog` prefix, through the launch context's log sink, except that the `Running
//! elevated` line names no program and no folder (`gog-elevated-log-names-no-path`, `logged_argument`).

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner;
use gamelib_launch::runner::spawn_async::{spawn_async, SpawnAsyncArgs, SpawnAsyncResult};
use gamelib_launch::runner::stream::NullSink;
use gamelib_log::format::is_js_space;
use gamelib_log::{Level, Prefix};

use crate::ctx::GogCtx;

/// The longest batch statement (UTF-16 units) that is sent as one elevated launch. CreateProcess caps a command
/// line at 32 767 characters, and a 32 560-character `-EncodedCommand` went through Start-Process on 2026-11-20;
/// 30 000 stays safely below both. A longer batch falls back to one prompt per step.
pub const MAX_BATCH_STATEMENT_CHARS: usize = 30_000;

/// One program to run elevated: its path, its argv and an optional working directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElevatedStep {
    pub file_path: String,
    pub args: Vec<String>,
    pub working_directory: Option<String>,
}

/// `startProcessStatement`'s second argument: `elevate` adds `-Verb RunAs`, `hidden` adds `-WindowStyle Hidden`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StartProcessOpts {
    pub elevate: bool,
    pub hidden: bool,
}

/// What an elevated launch can fail with. A fixed category: the OS's text can name a path (T-92-81).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElevationError {
    /// `powershell` could not be started (the TS let the rejection propagate, so no question is asked either).
    Spawn,
}

impl std::fmt::Display for ElevationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ElevationError::Spawn => f.write_str("elevated-spawn-failed"),
        }
    }
}

impl std::error::Error for ElevationError {}

/// `runElevatedSteps`' answer: how many `powershell` processes were started and how many of them failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElevatedRun {
    pub spawns: usize,
    pub failed: usize,
}

/// `runElevatedStepsWithRetry`' answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElevatedRetryRun {
    pub spawns: usize,
    pub failed: usize,
    pub attempts: usize,
}

pub type ElevatedFuture<'a> =
    Pin<Box<dyn Future<Output = Result<SpawnAsyncResult, ElevationError>> + Send + 'a>>;

/// Starts `powershell` with an argv and an optional working directory, and answers its result.
pub trait ElevatedSpawn: Send + Sync {
    fn spawn<'a>(&'a self, args: Vec<String>, cwd: Option<String>) -> ElevatedFuture<'a>;
}

/// `toPowerShellPathLiteral`: a single-quoted literal for a path handed to a wildcard-resolving parameter.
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

/// `toWindowsArgument`: one argv element quoted by the MSVCRT / CommandLineToArgvW rules (libuv's `quote_cmd_arg`).
/// Wrapped in double quotes only when empty or holding JS `\s` or a `"`; each embedded quote is backslash-escaped,
/// and the backslashes that precede a quote, or the closing quote, are doubled.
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
pub fn powershell_command_args(statement: &str) -> Vec<String> {
    vec![
        "-NoProfile".to_string(),
        "-NonInteractive".to_string(),
        "-Command".to_string(),
        statement.to_string(),
    ]
}

/// `startProcessStatement`: one Start-Process statement for a step.
pub fn start_process_statement(step: &ElevatedStep, opts: StartProcessOpts) -> String {
    let mut statement = format!("Start-Process -FilePath {}", path_literal(&step.file_path));
    if !step.args.is_empty() {
        statement.push_str(" -ArgumentList ");
        statement.push_str(&start_process_argument_list(&step.args));
    }
    if let Some(directory) = &step.working_directory {
        statement.push_str(" -WorkingDirectory ");
        statement.push_str(&path_literal(directory));
    }
    if opts.hidden {
        statement.push_str(" -WindowStyle Hidden");
    }
    if opts.elevate {
        statement.push_str(" -Verb RunAs");
    }
    statement.push_str(" -Wait");
    statement
}

/// `elevatedStartProcessArgs`: the `powershell.exe` argv that runs one step elevated.
pub fn elevated_start_process_args(step: &ElevatedStep) -> Vec<String> {
    powershell_command_args(&start_process_statement(
        step,
        StartProcessOpts {
            elevate: true,
            hidden: false,
        },
    ))
}

/// RFC 4648 section 4 base64 with padding. The crate has no base64 dependency and `Cargo.toml` is frozen (92-03).
pub fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(char::from(ALPHABET[(n >> 18) as usize & 63]));
        out.push(char::from(ALPHABET[(n >> 12) as usize & 63]));
        out.push(if chunk.len() > 1 {
            char::from(ALPHABET[(n >> 6) as usize & 63])
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            char::from(ALPHABET[n as usize & 63])
        } else {
            '='
        });
    }
    out
}

/// `Buffer.from(text, 'utf16le').toString('base64')`.
fn utf16le_base64(text: &str) -> String {
    let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64_encode(&bytes)
}

/// `batchStatement`: one Start-Process statement that launches a hidden `powershell.exe` running every step, one
/// statement per line, in order. `$ErrorActionPreference` is left alone on purpose: each step stays independent, so
/// one failing step does not stop the next.
pub fn batch_statement(steps: &[ElevatedStep], elevate: bool) -> String {
    let script = steps
        .iter()
        .map(|step| start_process_statement(step, StartProcessOpts::default()))
        .collect::<Vec<_>>()
        .join("\n");
    let encoded = utf16le_base64(&script);
    start_process_statement(
        &ElevatedStep {
            file_path: "powershell.exe".to_string(),
            args: vec![
                "-NoProfile".to_string(),
                "-NonInteractive".to_string(),
                "-EncodedCommand".to_string(),
                encoded,
            ],
            working_directory: None,
        },
        StartProcessOpts {
            elevate,
            hidden: true,
        },
    )
}

/// JavaScript's `string.length`: UTF-16 code units.
pub fn js_length(text: &str) -> usize {
    text.encode_utf16().count()
}

fn log(ctx: &GogCtx, level: Level, message: &str) {
    ctx.launch.log_sink.general(Prefix::Gog, level, message);
}

/// `spawnElevated`: one `powershell` run; a code other than 0 (a declined UAC prompt lands here, and so does a run
/// the shutdown ended) fails, logging the code and the length of its stderr (never its text).
async fn spawn_elevated(
    ctx: &GogCtx,
    spawn: &dyn ElevatedSpawn,
    args: Vec<String>,
    working_directory: Option<String>,
) -> Result<bool, ElevationError> {
    let result = spawn.spawn(args, working_directory).await?;
    if result.code == Some(0) {
        return Ok(false);
    }
    // JS joins the items with a space and prints a null code as nothing.
    let code = result.code.map(|c| c.to_string()).unwrap_or_default();
    log(
        ctx,
        Level::Warning,
        &format!(
            "Elevated step exited with code {code} stderrLength={}",
            js_length(&result.stderr)
        ),
    );
    Ok(true)
}

/// One argument of a `Running elevated` line as it is logged (`gog-elevated-log-names-no-path`): a folder or file is `<path>`
/// and a switch keeps its name (`/DIR=<path>`, `/supportDir=<path>`, `/VERYSILENT`). A switch's value or a plain argument is a
/// place when it holds a path separator or opens with a drive letter (`C:`); a name, a language or an id is not.
fn logged_argument(arg: &str) -> String {
    if arg.starts_with('/') || arg.starts_with('-') {
        return match arg.split_once('=') {
            Some((name, value)) if names_a_place(value) => format!("{name}=<path>"),
            _ => arg.to_string(),
        };
    }
    if names_a_place(arg) {
        "<path>".to_string()
    } else {
        arg.to_string()
    }
}

/// Whether `text` is a folder or a file: a path separator in it, or a drive letter and a colon first.
fn names_a_place(text: &str) -> bool {
    let mut chars = text.chars();
    let drive = matches!(
        (chars.next(), chars.next()),
        (Some(letter), Some(':')) if letter.is_ascii_alphabetic()
    );
    drive || text.contains('/') || text.contains('\\')
}

/// `runElevatedSteps`: runs the steps elevated. Several steps share ONE UAC prompt through [`batch_statement`]; a
/// batch that is too long, and a single step, elevate directly (one prompt per step). A failing step is counted,
/// never an error; a spawn that cannot start is [`ElevationError::Spawn`].
pub async fn run_elevated_steps(
    ctx: &GogCtx,
    spawn: &dyn ElevatedSpawn,
    steps: &[ElevatedStep],
) -> Result<ElevatedRun, ElevationError> {
    for step in steps {
        log(
            ctx,
            Level::Info,
            &format!(
                "Running elevated <path> {}",
                step.args
                    .iter()
                    .map(|arg| logged_argument(arg))
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
        );
    }
    if steps.is_empty() {
        return Ok(ElevatedRun {
            spawns: 0,
            failed: 0,
        });
    }
    if steps.len() > 1 {
        let statement = batch_statement(steps, true);
        if js_length(&statement) <= MAX_BATCH_STATEMENT_CHARS {
            log(
                ctx,
                Level::Info,
                &format!("Running {} elevated steps under one prompt", steps.len()),
            );
            let failed =
                spawn_elevated(ctx, spawn, powershell_command_args(&statement), None).await?;
            return Ok(ElevatedRun {
                spawns: 1,
                failed: usize::from(failed),
            });
        }
        log(
            ctx,
            Level::Warning,
            "Elevated batch is too long, elevating one step at a time",
        );
    }
    let mut spawns = 0;
    let mut failed = 0;
    for step in steps {
        spawns += 1;
        if spawn_elevated(
            ctx,
            spawn,
            elevated_start_process_args(step),
            step.working_directory.clone(),
        )
        .await?
        {
            failed += 1;
        }
    }
    Ok(ElevatedRun { spawns, failed })
}

/// `runElevatedStepsWithRetry`: runs the steps, and while the run reports a failed launch (a declined UAC prompt lands
/// there) asks whether to run them again. A retry re-runs every step, because the batch reports no per-step result;
/// GOG's silent installers are re-runnable. The loop is bounded only by the user's answers, and every retry is a new
/// UAC prompt the user must accept. The steps are the same objects through the same literal-safe quoting: nothing is
/// rebuilt. A spawn that cannot start propagates and asks nothing. The question is injected, so this module holds no UI.
///
/// A shutdown ends it (D-17): once the token is cancelled nothing is asked and no prompt is raised again, so a quit
/// during a question never starts another elevated launch. (The TS had no such check: a quit ended the sidecar.)
pub async fn run_elevated_steps_with_retry<F, Fut>(
    ctx: &GogCtx,
    spawn: &dyn ElevatedSpawn,
    steps: &[ElevatedStep],
    mut ask_retry: F,
) -> Result<ElevatedRetryRun, ElevationError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = bool>,
{
    if steps.is_empty() {
        return Ok(ElevatedRetryRun {
            spawns: 0,
            failed: 0,
            attempts: 0,
        });
    }
    let mut spawns = 0;
    let mut attempts = 0;
    loop {
        let run = run_elevated_steps(ctx, spawn, steps).await?;
        spawns += run.spawns;
        attempts += 1;
        if run.failed == 0 {
            return Ok(ElevatedRetryRun {
                spawns,
                failed: 0,
                attempts,
            });
        }
        log(
            ctx,
            Level::Warning,
            "Elevated steps failed, asking whether to retry",
        );
        if ctx.shutdown().token().is_cancelled() || !ask_retry().await {
            return Ok(ElevatedRetryRun {
                spawns,
                failed: run.failed,
                attempts,
            });
        }
    }
}

/// `gogUninstallerSwitches`: the silent-uninstall switches GOG Galaxy passes. `/KEEPSAVES` stops the keep-saved-games
/// dialog.
pub fn gog_uninstaller_switches(product_id: &str) -> Vec<String> {
    vec![
        "/VERYSILENT".to_string(),
        format!("/ProductId={product_id}"),
        "/galaxyclient".to_string(),
        "/KEEPSAVES".to_string(),
    ]
}

/// `gogUninstallStep`: the uninstaller as an elevated step, pointed at the install directory (92-23's).
pub fn gog_uninstall_step(
    uninstaller_path: &str,
    product_id: &str,
    install_directory: &str,
) -> ElevatedStep {
    let mut args = gog_uninstaller_switches(product_id);
    args.push(format!("/dir={install_directory}"));
    ElevatedStep {
        file_path: uninstaller_path.to_string(),
        args,
        working_directory: None,
    }
}

/// The `spawn_async` call for one elevated launch: the program is `powershell` (looked up by name, as the TS did),
/// the console window is hidden and there is no time limit, because the run waits on the user's answer to the UAC
/// prompt (bounded only by that answer, T-92-79).
pub fn spawn_async_args(args: Vec<String>, cwd: Option<String>) -> SpawnAsyncArgs {
    SpawnAsyncArgs {
        stream_id: String::new(),
        command: "powershell".to_string(),
        args,
        cwd,
        env: None,
        timeout_ms: None,
        windows_hide: true,
        observe: false,
    }
}

/// The production [`ElevatedSpawn`]: `gamelib_launch`'s `spawn_async`, a Helper with its own shutdown registrant,
/// ended by the shutdown token (D-17). A shutdown answers `aborted` with no code, which counts as a failed launch.
pub struct SpawnAsyncElevation {
    launch: Arc<LaunchCtx>,
}

impl SpawnAsyncElevation {
    pub fn new(launch: Arc<LaunchCtx>) -> SpawnAsyncElevation {
        SpawnAsyncElevation { launch }
    }
}

impl ElevatedSpawn for SpawnAsyncElevation {
    fn spawn<'a>(&'a self, args: Vec<String>, cwd: Option<String>) -> ElevatedFuture<'a> {
        Box::pin(async move {
            // The text of a start failure is the OS's and can name a path: a fixed category instead (T-92-81).
            spawn_async(
                &self.launch,
                spawn_async_args(args, cwd),
                Arc::new(NullSink),
            )
            .await
            .map_err(|_| ElevationError::Spawn)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elevation_base64_matches_the_rfc_4648_vectors() {
        // RFC 4648 section 10.
        for (plain, encoded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64_encode(plain.as_bytes()), encoded);
        }
    }

    #[test]
    fn elevation_batch_length_counts_utf16_units_not_utf8_bytes() {
        // 11 078 hiragana: 33 234 UTF-8 bytes for the text alone, but a UTF-16 length under the cap.
        let long = "\u{3042}".repeat(11_078);
        let steps = vec![
            ElevatedStep {
                file_path: "C:\\a.exe".to_string(),
                args: vec![long],
                working_directory: None,
            },
            ElevatedStep {
                file_path: "C:\\b.exe".to_string(),
                args: vec![String::new()],
                working_directory: None,
            },
        ];
        let statement = batch_statement(&steps, true);
        assert_eq!(js_length(&statement), MAX_BATCH_STATEMENT_CHARS);
        assert!(
            statement.len() == MAX_BATCH_STATEMENT_CHARS,
            "base64 is ASCII"
        );
    }

    #[test]
    fn elevation_log_line_writes_places_as_path_and_keeps_the_switches() {
        let line = |args: &[&str]| -> Vec<String> {
            args.iter().map(|arg| logged_argument(arg)).collect()
        };
        assert_eq!(
            line(&[
                "/VERYSILENT",
                "/DIR=C:\\Games\\Some Game",
                "/dir=/home/me/Games/Some Game",
                "/Language=English",
                "/ProductId=1313144493",
                "/lang-code=en-US",
                "/supportDir=D:",
                "/q",
            ]),
            [
                "/VERYSILENT",
                "/DIR=<path>",
                "/dir=<path>",
                "/Language=English",
                "/ProductId=1313144493",
                "/lang-code=en-US",
                "/supportDir=<path>",
                "/q",
            ]
        );
        // A plain argument is a place only when it looks like one.
        assert_eq!(
            line(&["it's", "C:\\a b", "x/y", "y"]),
            ["it's", "<path>", "<path>", "y"]
        );
    }

    #[test]
    fn elevation_spawn_is_a_hidden_untimed_powershell() {
        let call = spawn_async_args(vec!["-NoProfile".to_string()], Some("C:\\w".to_string()));
        assert_eq!(call.command, "powershell");
        assert!(call.windows_hide);
        assert_eq!(call.timeout_ms, None);
        assert_eq!(call.cwd.as_deref(), Some("C:\\w"));
        assert!(call.env.is_none() && !call.observe);
    }

    #[test]
    fn elevation_uninstall_step_carries_the_switches_then_the_directory() {
        let step = gog_uninstall_step("C:\\g\\unins000.exe", "12", "C:\\g");
        assert_eq!(step.file_path, "C:\\g\\unins000.exe");
        assert_eq!(
            step.args,
            [
                "/VERYSILENT",
                "/ProductId=12",
                "/galaxyclient",
                "/KEEPSAVES",
                "/dir=C:\\g"
            ]
        );
    }

    #[test]
    fn elevation_windows_argument_wraps_on_js_space_only() {
        // U+FEFF is JS whitespace (Rust's char::is_whitespace says no); U+0085 is not (Rust says yes).
        assert_eq!(windows_argument("a\u{feff}b"), "\"a\u{feff}b\"");
        assert_eq!(windows_argument("a\u{85}b"), "a\u{85}b");
        assert_eq!(windows_argument(""), "\"\"");
    }
}
