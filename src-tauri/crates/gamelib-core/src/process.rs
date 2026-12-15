//! Child-process seam: the trait the machines run against, the real implementations live elsewhere.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use tokio_util::sync::CancellationToken;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunOutput {
    /// `None` on spawn error or timeout.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// A long-lived child: its stdout lines, and a token whose cancellation kills it.
pub struct StreamingChild {
    pub lines: tokio::sync::mpsc::Receiver<String>,
    pub kill: tokio_util::sync::CancellationToken,
}

pub trait ProcessRunner: Send + Sync + 'static {
    fn run(&self, program: &str, argv: Vec<String>, timeout: Duration) -> BoxFuture<RunOutput>;
    /// Must be called from inside a tokio runtime.
    fn spawn_streaming(&self, program: &str, argv: Vec<String>) -> std::io::Result<StreamingChild>;
}

/// Default per-stream capture cap of a [`ProcSpec`]: 1 MiB (one engine or wine helper's stdout and
/// stderr rarely need more than a tail, and MoltenVK once wrote 3.37 GB, spike 059).
pub const DEFAULT_MAX_BUFFER: usize = 1024 * 1024;

/// Default size of one pipe read of a [`ProcSpec`] run: 8 KiB. A raw-chunk run hands the reader's
/// slices to its sink, so this is also the largest chunk the sink sees.
pub const DEFAULT_READ_CHUNK: usize = 8 * 1024;

/// Told the child's pid right after it started ([`ProcSpec::on_spawn`]). Runs on the thread that started the child, so it
/// must be quick and never block.
pub type SpawnHook = Arc<dyn Fn(u32) + Send + Sync>;

/// How long a run keeps reading a child's pipes after the child itself has exited (a descendant that
/// inherited a pipe, a wineserver or a daemonised helper, keeps it open long after).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PostExit {
    /// A bounded drain (2 s in the app): the default for every caller that does not say otherwise.
    #[default]
    Drain,
    /// The TS `resolveOn: 'exit'`: the pipes get this long after the exit, then the run resolves.
    Grace(Duration),
    /// The TS `resolveOn: 'close'`: the run resolves once every holder of a pipe has closed its end, however
    /// long that takes. The spec's cancel, timeout and the app shutdown still end it.
    UntilClosed,
}

/// Everything one engine or wine helper spawn needs that [`ProcessRunner::run`] cannot say: an
/// environment (added to, or replacing, the inherited one), a working directory, stdin text, an
/// output cap, a cancellation token and a stable label for the child registry (D-17).
///
/// `Debug` is written by hand and redacts `env` and `stdin`: an environment is where a per-spawn secret rides (the
/// bridge helper's launch secret, T-28-04), and stdin is where a spawn hands a child a credential. A `{:?}` of a spec,
/// from a diagnostic line, an error path or a failed assertion, names the env's keys and says nothing of any value.
#[derive(Clone)]
pub struct ProcSpec {
    pub program: String,
    pub argv: Vec<String>,
    /// Set on the child. Added to the inherited environment unless `replace_env` is set.
    pub env: Vec<(String, String)>,
    /// `true`: the child gets exactly `env` and nothing inherited.
    pub replace_env: bool,
    pub cwd: Option<PathBuf>,
    /// Written to the child's stdin and then closed. `None`: stdin is null.
    pub stdin: Option<String>,
    /// `None`: no time limit (the run still ends on `cancel` and on app shutdown).
    pub timeout: Option<Duration>,
    /// Per-stream cap in bytes on the captured stdout and on the captured stderr. Output past it
    /// is read and dropped, never held, and `SpecOutput::truncated` is set.
    pub max_buffer: usize,
    /// Cancelling it kills the child tree; the run returns `SpecOutput { cancelled: true, .. }`.
    pub cancel: Option<CancellationToken>,
    /// The child's name in the registry of spawned helpers (shown when one needs the hard kill).
    pub label: &'static str,
    /// Windows only: start the child without a console window, the `windowsHide: true` of the TS
    /// spawns (a GUI process that runs PowerShell or `reg.exe` would otherwise flash a console for
    /// each one; Phase 94, Pitfall 12). Ignored on unix. `false` for every spec that does not ask.
    pub hide_window: bool,
    /// The most bytes one pipe read takes, so the largest raw chunk a [`SpecRunner::run_streamed`]
    /// sink sees. [`DEFAULT_READ_CHUNK`] unless a spec asks for more: the command runner reads in
    /// 64 KiB slices, as Node's pipes hand them over (88.2-07, Pitfall 6).
    pub read_chunk: usize,
    /// What a run does about a pipe a descendant still holds after the child has exited
    /// ([`PostExit::Drain`] unless a spec asks otherwise).
    pub post_exit: PostExit,
    /// Told the child's pid once it has started (96.2-13): how a caller learns the pid of a child it cannot reach, so
    /// it can stamp it and signal exactly that process later. Never called for a child that did not start. `None` for
    /// every spec that does not ask.
    pub on_spawn: Option<SpawnHook>,
}

/// The placeholder `Debug` prints in place of an env value or the stdin text of a [`ProcSpec`].
const REDACTED: &str = "<redacted>";

impl std::fmt::Debug for ProcSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let env: Vec<(&str, &str)> = self
            .env
            .iter()
            .map(|(k, _)| (k.as_str(), REDACTED))
            .collect();
        f.debug_struct("ProcSpec")
            .field("program", &self.program)
            .field("argv", &self.argv)
            .field("env", &env)
            .field("replace_env", &self.replace_env)
            .field("cwd", &self.cwd)
            .field("stdin", &self.stdin.as_ref().map(|_| REDACTED))
            .field("timeout", &self.timeout)
            .field("max_buffer", &self.max_buffer)
            .field("cancel", &self.cancel)
            .field("label", &self.label)
            .field("hide_window", &self.hide_window)
            .field("read_chunk", &self.read_chunk)
            .field("post_exit", &self.post_exit)
            .field("on_spawn", &self.on_spawn.as_ref().map(|_| "<hook>"))
            .finish()
    }
}

impl ProcSpec {
    /// A spec that runs `program` with no arguments, the inherited environment, null stdin, no time
    /// limit and [`DEFAULT_MAX_BUFFER`]; set the fields the spawn needs on the result.
    pub fn new(label: &'static str, program: impl Into<String>) -> ProcSpec {
        ProcSpec {
            program: program.into(),
            argv: Vec::new(),
            env: Vec::new(),
            replace_env: false,
            cwd: None,
            stdin: None,
            timeout: None,
            max_buffer: DEFAULT_MAX_BUFFER,
            cancel: None,
            label,
            hide_window: false,
            read_chunk: DEFAULT_READ_CHUNK,
            post_exit: PostExit::Drain,
            on_spawn: None,
        }
    }
}

/// The per-line stdout callback of a [`SpecRunner`] run.
pub type LineSink = Box<dyn FnMut(&str) + Send>;

/// Which of a child's two output pipes a chunk of [`SpecRunner::run_streamed`] came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pipe {
    Stdout,
    Stderr,
}

/// The raw-chunk callback of a [`SpecRunner::run_streamed`] run: text as it arrives from either pipe,
/// not split into lines (a tool that redraws a progress meter with a bare `\r`, as curl does, never
/// writes a newline, so a line callback would see it only at exit).
pub type ChunkSink = Box<dyn FnMut(Pipe, &str) + Send>;

/// What a [`SpecRunner`] run produced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpecOutput {
    /// `None` when the program could not be spawned (the reason is in `stderr`), when the run was
    /// timed out or cancelled, or when a signal ended the child.
    pub code: Option<i32>,
    /// At most `max_buffer` bytes, lossily decoded.
    pub stdout: String,
    /// At most `max_buffer` bytes, lossily decoded.
    pub stderr: String,
    pub timed_out: bool,
    /// The spec's `cancel` token, or the app-wide shutdown token, ended the run.
    pub cancelled: bool,
    /// Either stream produced more than `max_buffer` bytes.
    pub truncated: bool,
    /// The signal number that ended the child (unix), when one did and the run was not cancelled or
    /// timed out by GameLib. `code` is `None` then too.
    pub signal: Option<i32>,
}

/// The one spawn seam of the engine and wine domain crates (D-17). Implemented only by
/// `gamelib_proc::spec::SpecProcRunner`, which spawns through gamelib-proc, so every child it
/// starts is registered and reaped with GameLib.
pub trait SpecRunner: Send + Sync + 'static {
    /// Runs `spec` to completion, timeout, cancellation or app shutdown. `on_line` sees each stdout
    /// line (without its line ending) as it arrives, whether or not the capture cap has been hit.
    /// Must be polled inside a tokio runtime.
    fn run(&self, spec: ProcSpec, on_line: Option<LineSink>) -> BoxFuture<SpecOutput>;

    /// Like [`SpecRunner::run`], but `on_chunk` sees the raw text of BOTH pipes as it arrives (no line
    /// splitting, a multi-byte character never cut in half). The capture caps and the returned
    /// [`SpecOutput`] are the same as `run`'s.
    ///
    /// The default runs the spec to the end and then hands over what was captured, stdout first: a fake
    /// that only scripts a final output keeps working, but only [`SpecRunner`] implementations that
    /// override this stream while the child runs (the app's does).
    fn run_streamed(&self, spec: ProcSpec, mut on_chunk: ChunkSink) -> BoxFuture<SpecOutput> {
        let run = self.run(spec, None);
        Box::pin(async move {
            let output = run.await;
            if !output.stdout.is_empty() {
                on_chunk(Pipe::Stdout, &output.stdout);
            }
            if !output.stderr.is_empty() {
                on_chunk(Pipe::Stderr, &output.stderr);
            }
            output
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_spec_does_not_hide_its_window() {
        assert!(!ProcSpec::new("process-test", "program").hide_window);
    }

    #[test]
    fn debug_of_a_spec_names_the_env_keys_and_never_a_value_or_the_stdin_text() {
        // A 64-hex launch secret, the shape the bridge helper's per-spawn secret takes.
        let secret = "9f".repeat(32);
        let mut spec = ProcSpec::new("process-test", "/bin/helper");
        spec.argv = vec!["--appid".to_string(), "206060".to_string()];
        spec.env = vec![("GAMELIB_BRIDGE_SECRET".to_string(), secret.clone())];
        spec.stdin = Some(format!("password={secret}"));
        let shown = format!("{spec:?}");
        assert!(!shown.contains(&secret), "the secret leaked: {shown}");
        assert!(
            !format!("{:#?}", spec).contains(&secret),
            "the pretty form leaked"
        );
        assert!(shown.contains("GAMELIB_BRIDGE_SECRET"), "{shown}");
        assert!(shown.contains("/bin/helper") && shown.contains("206060"));
        assert!(shown.contains("process-test"));
        assert!(shown.contains("<redacted>"));
        // The values are still there for the run itself.
        assert_eq!(spec.env[0].1, secret);
    }

    #[test]
    fn a_new_spec_keeps_the_bounded_drain() {
        assert_eq!(
            ProcSpec::new("process-test", "program").post_exit,
            PostExit::Drain
        );
    }
}
