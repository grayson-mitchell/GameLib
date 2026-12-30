//! Comet, GOG's Galaxy helper, beside a launch (`games.ts:941-1014`, D-17, D-07). Comet runs for the length of the game's run
//! so the game's Galaxy features (achievements, overlay, friends) work, and is stopped when the run settles.
//!
//! **The process.** Comet is a `SpawnClass::Helper` through the runner seam (`ctx.runner()`, abort id [`COMET_ABORT_ID`], no
//! `log_targets`): it dies with GameLib, never outlives it. It is polled beside the game's run in the launch's own future (no
//! detached task, Decision 2), and holds a `gog-comet` [`gamelib_core::shutdown::Registrant`] for exactly as long as it is in
//! flight. It is stopped by [`Comet::stop`] (`abort_run`, awaited within [`COMET_STOP_BOUND`]) when the game's run settles,
//! and when the shutdown token fires.
//!
//! **Skip rules**, in the TS order: no stored username; `experimentalFeatures.cometSupport === false`; credentials that are
//! missing, or lack the access token, refresh token or user id (a Warning under `Gog`, and the game still launches).
//!
//! **Tokens and the account** are on comet's argv (`--access-token`, `--refresh-token`, `--user-id`, `--username`: all four
//! are `SENSITIVE_FLAGS`, so every line the runner logs of the command redacts their values). Each value is joined to its
//! flag, `<flag>=<value>`, because comet reads an argument of its own that begins with a dash as an option, and a GOG token
//! can begin with one: it then exited at once (quick 261230-qo8). comet's output is untrusted
//! and may echo them: [`CometSink`] replaces both tokens and the user id ([`comet_secrets`]) with `<redacted>` before a line
//! reaches the `comet` runner log (T-92-131). No token, user id or user name is in a log line or an answer here.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::process::Pipe;
use gamelib_core::shutdown::Registrant;
use gamelib_engine::config::global_settings_merged;
use gamelib_engine::jsutil::js_truthy;
use gamelib_launch::runner::call_runner::{
    EnvList, ExecResult, RunnerCallArgs, RunnerHost, RunnerProps, SpawnClassArg,
};
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_launch::runner::RunnerName;
use gamelib_log::frame::{target_of, FrameTarget};
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use serde_json::Value;

use crate::auth::credentials;
use crate::auth::user::stored_user_data;
use crate::ctx::GogCtx;
use crate::runner::resolve_comet_bin;

/// The id comet runs under: the abort table, the shutdown registrant and the TS `LongLivedHandle` all name it.
pub const COMET_ABORT_ID: &str = "gog-comet";

/// The longest [`Comet::stop`] waits for comet to answer after it was told to end (D-17).
pub const COMET_STOP_BOUND: Duration = Duration::from_secs(2);

const REDACTED: &str = "<redacted>";

fn log_gog(ctx: &GogCtx, level: Level, text: &str) {
    ctx.launch.log_sink.general(Prefix::Gog, level, text);
}

/// `secret` split and joined: tokens can contain regex metacharacters, so no pattern is built from them.
pub fn redact_secrets(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_string();
    for secret in secrets {
        if !secret.is_empty() {
            out = out
                .split(secret.as_str())
                .collect::<Vec<_>>()
                .join(REDACTED);
        }
    }
    out
}

/// What [`CometSink`] replaces in comet's output: both tokens, and the user id, which is in the path of the request URLs
/// comet prints with an error. An empty value is left out.
fn comet_secrets(access: &str, refresh: &str, user_id: &str) -> Vec<String> {
    // Not the user name: comet never prints it, and replacing a short name inside every line would damage the log.
    [access, refresh, user_id]
        .into_iter()
        .filter(|secret| !secret.is_empty())
        .map(str::to_string)
        .collect()
}

/// One of comet's arguments: `value` joined to its flag, so that a value beginning with a dash is not read as an option.
fn joined(flag: &str, value: &str) -> String {
    format!("{flag}={value}")
}

/// How much of the end of `text` could still become the start of a secret: the longest tail that is a proper prefix of one (at
/// most the longest secret less one byte), on a character boundary.
fn held_tail(text: &str, secrets: &[String]) -> usize {
    let longest = secrets.iter().map(String::len).max().unwrap_or(0);
    for (at, _) in text.char_indices() {
        let tail = &text[at..];
        if tail.len() >= longest {
            continue;
        }
        if secrets
            .iter()
            .any(|secret| secret.len() > tail.len() && secret.starts_with(tail))
        {
            return tail.len();
        }
    }
    0
}

struct SinkState {
    /// Whether the next write is the log's first (it carries the rotation).
    first: bool,
    /// Per pipe, the tail of what arrived that may be the start of a token a later chunk finishes.
    held: [String; 2],
}

/// What comet's output goes through on its way to the `comet` runner log (`getRunnerLogWriter('comet', { disableLogs })`):
/// the secrets are replaced, and a disabled log (the global `disableLogs`) sends nothing. The first write carries the log's
/// rotation.
///
/// A token can arrive in two chunks (a pipe cuts where it likes), so each pipe keeps back the tail of its text that could still
/// become the start of a token ([`held_tail`]: at most the longest token less one byte) and joins it to the next chunk before the
/// replacement; whatever is still held when comet stops is written by [`CometSink::flush`]. The TS replaced inside each chunk
/// alone, so a token cut in two reached the log in two pieces (`gog-comet-redacts-tokens-across-chunks`, D-13 (b)).
pub struct CometSink {
    log: Arc<dyn LaunchLogSink>,
    secrets: Vec<String>,
    disabled: bool,
    state: Mutex<SinkState>,
}

impl CometSink {
    pub fn new(log: Arc<dyn LaunchLogSink>, secrets: Vec<String>, disabled: bool) -> CometSink {
        CometSink {
            log,
            secrets,
            disabled,
            state: Mutex::new(SinkState {
                first: true,
                held: [String::new(), String::new()],
            }),
        }
    }

    /// `logWriter.writeString(text)` on the comet runner log.
    fn write(&self, text: &str) {
        if self.disabled || text.is_empty() {
            return;
        }
        let Ok(target) = target_of(FrameTarget {
            kind: "runner".to_string(),
            app_name: None,
            runner: Some("comet".to_string()),
            log_type: None,
        }) else {
            return;
        };
        let rotate =
            std::mem::take(&mut self.state.lock().unwrap_or_else(|e| e.into_inner()).first);
        self.log.submit(vec![TargetBatch {
            target,
            rotate,
            entries: vec![Entry::Raw(text.to_string())],
        }]);
    }

    /// Writes what each pipe still holds. Called once, when comet has stopped.
    pub fn flush(&self) {
        let held: Vec<String> = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.held.iter_mut().map(std::mem::take).collect()
        };
        for text in held {
            self.write(&text);
        }
    }
}

impl OutputSink for CometSink {
    fn chunk(&self, pipe: Pipe, text: &str) {
        let slot = usize::from(pipe == Pipe::Stderr);
        let ready = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let mut buffer = std::mem::take(&mut state.held[slot]);
            buffer.push_str(text);
            let redacted = redact_secrets(&buffer, &self.secrets);
            let keep = held_tail(&redacted, &self.secrets);
            let at = redacted.len() - keep;
            state.held[slot] = redacted[at..].to_string();
            redacted[..at].to_string()
        };
        self.write(&ready);
    }
}

/// Why comet is not started for this launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// No stored user, or one with no username.
    NoUser,
    /// `experimentalFeatures.cometSupport === false`.
    SupportOff,
    /// The credentials are unavailable (offline or signed out) or incomplete: the game still launches.
    NoCredentials,
}

/// The skip rules before the credentials are fetched (`games.ts:956-961`): the stored username, which is also comet's
/// `--username`, or why comet is skipped.
fn username_or_skip(ctx: &GogCtx) -> Result<String, Skip> {
    let username = stored_user_data(ctx)
        .and_then(|user| user.get("username").cloned())
        .filter(js_truthy)
        .and_then(|name| name.as_str().map(str::to_string));
    let Some(username) = username else {
        return Err(Skip::NoUser);
    };
    let settings = global_settings_merged(&ctx.launch.engine, &ctx.launch.engine.settings_facts);
    let support = settings
        .get("experimentalFeatures")
        .and_then(|features| features.get("cometSupport"));
    if support == Some(&Value::Bool(false)) {
        return Err(Skip::SupportOff);
    }
    Ok(username)
}

/// Comet while it runs. Dropping it without [`Comet::stop`] leaves the run to the runner's own drop handling.
pub struct Comet<'a> {
    ctx: &'a GogCtx,
    sink: Arc<CometSink>,
    run: Pin<Box<dyn Future<Output = ExecResult> + Send + 'a>>,
    finished: bool,
    _registrant: Registrant,
}

/// Starts comet when the launch's rules allow it, and logs `Launching Comet!`. `None` is a skip (the game still launches).
pub async fn start<'a>(ctx: &'a GogCtx, host: &'a RunnerHost) -> Option<Comet<'a>> {
    let username = username_or_skip(ctx).ok()?;
    // quick 261110-vdk: `--from-heroic` hard-codes Heroic's config dir, so comet runs in token mode from the credentials
    // GameLib already holds.
    let credentials = credentials::get(ctx, host).await;
    let complete = credentials.as_ref().and_then(|c| {
        Some((
            c.access_token().filter(|t| !t.is_empty())?.to_string(),
            c.refresh_token().filter(|t| !t.is_empty())?.to_string(),
            c.user_id().filter(|t| !t.is_empty())?.to_string(),
        ))
    });
    let Some((access, refresh, user_id)) = complete else {
        log_gog(
            ctx,
            Level::Warning,
            "Comet not started: GOG credentials unavailable (offline or signed out); Galaxy features disabled for this session",
        );
        return None;
    };
    let Ok((dir, bin)) = resolve_comet_bin(ctx) else {
        log_gog(
            ctx,
            Level::Warning,
            "Comet not started: the comet binary could not be found",
        );
        return None;
    };
    let settings = global_settings_merged(&ctx.launch.engine, &ctx.launch.engine.settings_facts);
    let disabled = settings.get("disableLogs").is_some_and(js_truthy);
    let sink = Arc::new(CometSink::new(
        ctx.launch.log_sink.clone(),
        comet_secrets(&access, &refresh, &user_id),
        disabled,
    ));
    let args = RunnerCallArgs {
        stream_id: String::new(),
        command_parts: vec![
            joined("--access-token", &access),
            joined("--refresh-token", &refresh),
            joined("--user-id", &user_id),
            joined("--username", &username),
            "--quit".to_string(),
        ],
        runner: RunnerProps {
            name: RunnerName::Gog,
            bin,
            dir,
            log_prefix: "Gog".to_string(),
        },
        env: EnvList(Vec::new()),
        wrappers: Vec::new(),
        log_message_prefix: None,
        log_targets: Vec::new(),
        log_sanitizer: None,
        abort_id: Some(COMET_ABORT_ID.to_string()),
        track_key: None,
        cwd: None,
        skip_error_handler: true,
        observe: true,
        spawn_class: SpawnClassArg::Helper,
        game_program: None,
    };
    let registrant = ctx.shutdown().register(COMET_ABORT_ID);
    let mut run: Pin<Box<dyn Future<Output = ExecResult> + Send + 'a>> =
        Box::pin(ctx.runner().run(args, host, sink.clone()));
    // One poll starts the run (the spawn, and whatever it printed at once); the launch's own run is polled after it.
    let finished = tokio::select! {
        biased;
        _ = &mut run => true,
        _ = std::future::ready(()) => false,
    };
    log_gog(ctx, Level::Info, "Launching Comet!");
    Some(Comet {
        ctx,
        sink,
        run,
        finished,
        _registrant: registrant,
    })
}

impl<'a> Comet<'a> {
    /// Runs `game` to its end with comet beside it. Comet that ends by itself (its `--quit`) is not started again; a
    /// shutdown that begins while the game runs ends comet, never the game.
    pub async fn alongside<T>(&mut self, game: impl Future<Output = T>) -> T {
        tokio::pin!(game);
        let token = self.ctx.shutdown().token();
        let mut told = false;
        loop {
            tokio::select! {
                biased;
                out = &mut game => return out,
                _ = &mut self.run, if !self.finished => self.finished = true,
                _ = token.cancelled(), if !told => {
                    told = true;
                    self.ctx.runner().abort_run(&self.ctx.launch, COMET_ABORT_ID);
                }
            }
        }
    }

    /// `Killing Comet!`, then the end of the run: told through the abort table and awaited within [`COMET_STOP_BOUND`].
    pub async fn stop(mut self) {
        log_gog(self.ctx, Level::Info, "Killing Comet!");
        if !self.finished {
            self.ctx
                .runner()
                .abort_run(&self.ctx.launch, COMET_ABORT_ID);
            let _ = tokio::time::timeout(COMET_STOP_BOUND, &mut self.run).await;
        }
        self.sink.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Lines(Mutex<Vec<String>>);

    impl LaunchLogSink for Lines {
        fn stamp(&self) -> (u64, i32) {
            (0, 0)
        }

        fn submit(&self, batches: Vec<TargetBatch>) {
            for batch in batches {
                for entry in batch.entries {
                    if let Entry::Raw(text) = entry {
                        self.0.lock().unwrap().push(text);
                    }
                }
            }
        }

        fn general(&self, _prefix: Prefix, _level: Level, _msg: &str) {}
    }

    const ACCESS: &str = "planted-access-token-0123456789";
    const REFRESH: &str = "planted-refresh-token-9876543210";

    fn sink() -> (Arc<Lines>, CometSink) {
        let lines = Arc::new(Lines::default());
        let sink = CometSink::new(
            lines.clone(),
            vec![ACCESS.to_string(), REFRESH.to_string()],
            false,
        );
        (lines, sink)
    }

    fn written(lines: &Lines) -> String {
        lines.0.lock().unwrap().concat()
    }

    #[test]
    fn a_token_cut_in_two_never_reaches_the_log_in_pieces() {
        for at in 1..ACCESS.len() {
            let (lines, sink) = sink();
            sink.chunk(Pipe::Stdout, &format!("access={}", &ACCESS[..at]));
            // The first piece, held back, is not in the log yet.
            assert_eq!(written(&lines), "access=", "cut at {at}");
            sink.chunk(Pipe::Stdout, &format!("{} end\n", &ACCESS[at..]));
            sink.flush();
            assert_eq!(written(&lines), "access=<redacted> end\n", "cut at {at}");
        }
    }

    #[test]
    fn a_token_cut_in_three_is_redacted_and_the_text_around_it_is_kept() {
        let (lines, sink) = sink();
        sink.chunk(Pipe::Stderr, "x ");
        sink.chunk(Pipe::Stderr, &REFRESH[..6]);
        sink.chunk(Pipe::Stderr, &REFRESH[6..20]);
        sink.chunk(Pipe::Stderr, &format!("{} y", &REFRESH[20..]));
        sink.flush();
        assert_eq!(written(&lines), "x <redacted> y");
    }

    #[test]
    fn a_tail_that_never_becomes_a_token_is_written_when_comet_stops() {
        let (lines, sink) = sink();
        sink.chunk(Pipe::Stdout, "ends like a token: planted-acc");
        assert_eq!(written(&lines), "ends like a token: ");
        sink.flush();
        assert_eq!(written(&lines), "ends like a token: planted-acc");
    }

    #[test]
    fn the_two_pipes_keep_their_tails_apart() {
        let (lines, sink) = sink();
        sink.chunk(Pipe::Stdout, &ACCESS[..10]);
        sink.chunk(Pipe::Stderr, &ACCESS[10..]);
        sink.flush();
        // Neither pipe held a whole token, so both halves are written as they are (and neither is a secret by itself).
        assert!(!written(&lines).contains("<redacted>"));
    }

    #[test]
    fn text_with_multibyte_characters_is_held_on_a_character_boundary() {
        let (lines, sink) = sink();
        sink.chunk(Pipe::Stdout, "caf\u{e9} \u{1f3ae} ");
        sink.chunk(Pipe::Stdout, &ACCESS[..5]);
        sink.chunk(Pipe::Stdout, &ACCESS[5..]);
        sink.flush();
        assert_eq!(written(&lines), "caf\u{e9} \u{1f3ae} <redacted>");
    }

    #[test]
    fn the_user_id_in_a_request_url_comet_prints_is_redacted() {
        const USER: &str = "40000000000000001";
        let lines = Arc::new(Lines::default());
        let sink = CometSink::new(lines.clone(), comet_secrets(ACCESS, REFRESH, USER), false);
        sink.chunk(
            Pipe::Stderr,
            &format!("error for url (https://gameplay.gog.com/clients/1/users/{USER}/sessions)\n"),
        );
        sink.chunk(Pipe::Stdout, &format!("{ACCESS} {REFRESH}\n"));
        sink.flush();
        assert_eq!(
            written(&lines),
            "error for url (https://gameplay.gog.com/clients/1/users/<redacted>/sessions)\n\
             <redacted> <redacted>\n"
        );
    }

    #[test]
    fn a_disabled_log_writes_nothing_and_keeps_nothing() {
        let lines = Arc::new(Lines::default());
        let sink = CometSink::new(lines.clone(), vec![ACCESS.to_string()], true);
        sink.chunk(Pipe::Stdout, ACCESS);
        sink.flush();
        assert!(written(&lines).is_empty());
    }
}
