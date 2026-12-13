//! The DRM bottle stage's effect ports (Phase 97.1-08, D-09): everything the stage and the restore do that is not a file
//! write inside the bottle goes through one of three ports.
//!
//! | Port | What it is | Production |
//! | --- | --- | --- |
//! | [`WineRegPort`] | one wine `reg add` of the game's own bottle, bounded | [`ProdWineReg`]: gamelib-wine's `run_wine_command` |
//! | [`BottleProcPort`] | the bottle's live processes for the timeout log, and the end of the stage's own wine session | [`ProdBottleProc`]: `ps` through the engine's `run_tool`, and [`crate::bottle::stop::end_session_with`] |
//! | [`DepotSelectPort`] | the depot download of a game's original `steam_api(64).dll` | [`ProdDepotSelect`]: `gamelib_steaminstall::bridge_ops::select_files_with` |
//!
//! Every spawn is gamelib-proc's helper class (through `run_wine_command`, `run_tool` and the engine's kill ops): nothing in
//! `drm/` spawns or signals a process of its own, and every production fill holds a `steambridge-drm` registrant for as
//! long as its work is in flight (D-09, T-97.1-30).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_steaminstall::bridge_ops::{select_files_with, SelectFilesArgs};
use gamelib_steaminstall::job::random_job_id;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::InstallCtx;
use gamelib_wine::ctx::WineCtx;
use gamelib_wine::wine_cmd::command::{run_wine_command, WineCommandArgs};
use gamelib_wine::wine_cmd::WineHost;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::bottle::stop::end_session_with;
use crate::bottle::{BottleCtx, BottleFacts};
use crate::clone::ports::RunToolPort;

/// The bottle a stage acts on, as the ports are told of it: always the game's own `GameLibSteamBridge-<appId>` bottle (the
/// stage refuses any other before it calls a port, T-97.1-28).
#[derive(Debug, Clone, PartialEq)]
pub struct BottleTarget {
    pub app_id: String,
    pub bottle_name: String,
    /// The bottle's directory under CrossOver's `Bottles` folder.
    pub bottle_dir: PathBuf,
    /// The settings the wine command runs with (`GameSettings`: the bottle's prefix and the wine version of the clone).
    pub settings: Value,
    /// The clone runner's `bin` directory whose `wineserver` ends the stage's own session; `None` takes CrossOver's.
    pub runner_bin_dir: Option<PathBuf>,
}

/// What one `reg add` answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegAddOutcome {
    /// The command ran to its end: its exit code (`None` when it never started or was signalled), what it wrote to stderr
    /// and what the session printed, delivered once the command ended.
    Done {
        code: Option<i32>,
        stderr: String,
        output: String,
    },
    /// The command did not end within its bound. The port has already ended the command and its tree.
    TimedOut,
}

/// One wine `reg add` of the game's own bottle, bounded by `timeout_ms`.
pub trait WineRegPort: Send + Sync {
    /// Runs `argv` (`reg add <key> /v <name> /t REG_SZ /d <data> /f`, no shell) under the bottle's wine. Never fails: a
    /// command that did not run is a [`RegAddOutcome::Done`] with no code.
    fn reg_add(
        &self,
        target: BottleTarget,
        argv: Vec<String>,
        timeout_ms: u64,
    ) -> BoxFuture<RegAddOutcome>;
}

/// The bottle's live processes and the end of the stage's own wine session.
pub trait BottleProcPort: Send + Sync {
    /// `<pid>:<pcpu>:<name>` for each process whose command line mentions the bottle or the DRM runners, for the timeout
    /// log. Best effort: a listing that fails is an empty list.
    fn list_bottle_processes(&self, bottle_dir: PathBuf) -> BoxFuture<Vec<String>>;

    /// Ends the wine session a timed-out `reg add` left behind, so the retry starts a fresh one (the bottle's own
    /// `wineserver -k`, then the engine's reap of what it left). Best effort: it never fails.
    fn end_stage_session(&self, target: BottleTarget) -> BoxFuture<()>;
}

/// The depot download of the originals a restore needs (`steaminstall_select_files`).
pub trait DepotSelectPort: Send + Sync {
    /// Downloads only `args.select_paths` of the app's depots into the staging `steamapps` of `args.opts`. Answers the op's
    /// own shape, `{ status, files, error? }`, and never fails. A cancelled `cancel` ends the download.
    fn select_files(&self, args: SelectFilesArgs, cancel: CancellationToken) -> BoxFuture<Value>;
}

// ---------------------------------------------------------------------------------------------
// The production fills
// ---------------------------------------------------------------------------------------------

/// The name a production port is registered under with the shutdown registry, for exactly as long as its work is in flight
/// (D-09, T-97.1-30).
pub const PORT_REGISTRANT: &str = "steambridge-drm";

/// What a port answers when the shell's context is not installed yet.
pub const NOT_READY: &str = "steambridge:drm-not-ready";

/// `reg add` through gamelib-wine: the bottle's own wine, `wait: false` (the exit code of `reg.exe` proves the write, and
/// `wineserver --wait` blocks until the bottle's wineserver exits, which can be never), settled on the command's exit and not
/// on its pipes' close (a fresh wine session inherits the pipes and outlives `reg.exe`, so settling on close timed the
/// server, not the write; debug `drm-bottle-stage-reg-add-hang`).
///
/// Every call is `run_wine_command`, which spawns through the wine context's `proc` seam (gamelib-proc, helper class), so
/// the command and its tree end when the bound passes and when the app's shutdown token fires. A `steambridge-drm` registrant
/// is held for exactly the call, so a quit waits for the write, or ends it, and never hangs on it (T-97.1-30).
pub struct ProdWineReg {
    ctx: Box<dyn Fn() -> Option<Arc<WineCtx>> + Send + Sync>,
    host: Box<dyn Fn() -> WineHost + Send + Sync>,
    shutdown: Shutdown,
}

impl ProdWineReg {
    /// `ctx` is the shell's installed wine context (`None` before it exists), `host` the process facts of a wine command,
    /// and `shutdown` the registry the call registers with (production: `gamelib_core::shutdown::global()`).
    pub fn new(
        ctx: impl Fn() -> Option<Arc<WineCtx>> + Send + Sync + 'static,
        host: impl Fn() -> WineHost + Send + Sync + 'static,
        shutdown: Shutdown,
    ) -> ProdWineReg {
        ProdWineReg {
            ctx: Box::new(ctx),
            host: Box::new(host),
            shutdown,
        }
    }
}

fn not_run(why: &str) -> RegAddOutcome {
    RegAddOutcome::Done {
        code: None,
        stderr: why.to_string(),
        output: String::new(),
    }
}

impl WineRegPort for ProdWineReg {
    fn reg_add(
        &self,
        target: BottleTarget,
        argv: Vec<String>,
        timeout_ms: u64,
    ) -> BoxFuture<RegAddOutcome> {
        let ctx = (self.ctx)();
        let mut host = (self.host)();
        let shutdown = self.shutdown.clone();
        Box::pin(async move {
            let Some(ctx) = ctx else {
                return not_run(NOT_READY);
            };
            // In flight from here to the answer, and no longer. Once shutdown has started nothing new runs.
            let _registrant = shutdown.register(PORT_REGISTRANT);
            let token = shutdown.token();
            if token.is_cancelled() {
                return not_run("cancelled");
            }
            let Ok(args) = serde_json::from_value::<WineCommandArgs>(json!({
                "gameSettings": target.settings,
                "commandParts": argv,
                "wait": false,
                "protonVerb": "run",
                "resolveOnExit": true,
            })) else {
                return not_run("steambridge:drm-bad-args");
            };
            host.bound = Some(Duration::from_millis(timeout_ms));
            host.cancel = Some(token.child_token());
            let result = run_wine_command(&ctx, args, &host).await;
            if result.timed_out {
                RegAddOutcome::TimedOut
            } else if result.cancelled {
                not_run("cancelled")
            } else {
                RegAddOutcome::Done {
                    code: result.code,
                    output: format!("{}{}", result.stdout, result.stderr),
                    stderr: result.stderr,
                }
            }
        })
    }
}

/// The most processes one listing line may hold the exe name of, and the bounds of the `ps` run: 3 s, as the TypeScript's.
const PS_TIMEOUT_MS: u64 = 3000;

/// The end of the stage's own session is bounded at 5 s.
const END_SESSION_MS: u64 = 5000;

/// The path of the stage's own runner clone, as a command line spells it.
const RUNNERS_MARK: &str = "steam-bridge/drm/runners/";

/// `<pid>:<pcpu>:<name>` for each line of `ps -axww -o pid=,pcpu=,command=` whose command line mentions `bottle_dir` or the
/// DRM runners. The name is cut at the first `.exe` or wine binary name, never by splitting on spaces (paths hold
/// `Application Support`).
pub fn parse_bottle_processes(ps_output: &str, bottle_dir: &str) -> Vec<String> {
    let mut entries = Vec::new();
    for line in ps_output.split('\n') {
        let Some((pid, pcpu, command)) = split_ps_line(line) else {
            continue;
        };
        if !command.contains(bottle_dir) && !command.contains(RUNNERS_MARK) {
            continue;
        }
        let name = exe_name(command)
            .or_else(|| wine_name(command))
            .unwrap_or("unknown");
        entries.push(format!("{pid}:{pcpu}:{name}"));
    }
    entries
}

/// `^\s*(\d+)\s+([\d.]+)\s+(.*)$`: the pid, the cpu share and the command of one `ps` line.
fn split_ps_line(line: &str) -> Option<(&str, &str, &str)> {
    let line = line.trim_start();
    let pid_end = line
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(line.len());
    let (pid, rest) = line.split_at(pid_end);
    if pid.is_empty() || !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    let cpu_end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(rest.len());
    let (pcpu, rest) = rest.split_at(cpu_end);
    if pcpu.is_empty() || !rest.starts_with(char::is_whitespace) {
        return None;
    }
    Some((pid, pcpu, rest.trim_start()))
}

/// `/([^/\\]+?\.exe)(?=\s|$)/i`: the first path segment, from its start, up to the first `.exe` that is followed by white
/// space or the end of the line.
fn exe_name(command: &str) -> Option<&str> {
    let mut start = 0;
    for segment in command.split(['/', '\\']) {
        let end_of_segment = start + segment.len();
        let lower = segment.to_ascii_lowercase();
        let mut from = 0;
        while let Some(at) = lower[from..].find(".exe") {
            let exe_end = from + at + 4;
            // `[^/\\]+?` needs one character before `.exe`.
            let followed = command[start + exe_end..].chars().next();
            if from + at > 0 && followed.is_none_or(char::is_whitespace) {
                return Some(&command[start..start + exe_end]);
            }
            from += at + 1;
        }
        start = end_of_segment + 1;
    }
    None
}

/// `/([^/\\\s]*wine[^/\\\s]*)(?=\s|$)/i`: the first run of characters that are no separator and no white space, holding
/// `wine`, followed by white space or the end of the line.
fn wine_name(command: &str) -> Option<&str> {
    let mut start = None;
    let end = command.len();
    for (at, c) in command.char_indices().chain(std::iter::once((end, ' '))) {
        let is_break = c == '/' || c == '\\' || c.is_whitespace();
        match (start, is_break) {
            (None, false) => start = Some(at),
            (Some(from), true) => {
                let run = &command[from..at];
                let followed_ok = at == end || c.is_whitespace();
                if followed_ok && run.to_ascii_lowercase().contains("wine") {
                    return Some(run);
                }
                start = None;
            }
            _ => {}
        }
    }
    None
}

/// The facts the end of a stage session reads at every call (the protected names and the wine binaries that hint where
/// CrossOver is).
type FactsProvider = Box<dyn Fn() -> BottleFacts + Send + Sync>;

/// [`BottleProcPort`]: the bottle's processes through the engine's `run_tool` (`ps`, one of its five allowlisted programs, so
/// the child is spawned through gamelib-proc's helper class), and the end of the stage's own wine session through
/// [`end_session_with`], whose engine ops run `wineserver -k` for the bottle's own prefix and then reap what it left. Nothing
/// here signals a process of its own (the Rust shutdown contract).
pub struct ProdBottleProc {
    tools: Arc<dyn RunToolPort>,
    bottle: BottleCtx,
    facts: FactsProvider,
}

impl ProdBottleProc {
    pub fn new(
        tools: Arc<dyn RunToolPort>,
        bottle: BottleCtx,
        facts: impl Fn() -> BottleFacts + Send + Sync + 'static,
    ) -> ProdBottleProc {
        ProdBottleProc {
            tools,
            bottle,
            facts: Box::new(facts),
        }
    }
}

impl BottleProcPort for ProdBottleProc {
    fn list_bottle_processes(&self, bottle_dir: PathBuf) -> BoxFuture<Vec<String>> {
        let tools = Arc::clone(&self.tools);
        Box::pin(async move {
            let run = tools
                .run(
                    "/bin/ps",
                    ["-axww", "-o", "pid=,pcpu=,command="]
                        .map(str::to_string)
                        .to_vec(),
                    PS_TIMEOUT_MS,
                    None,
                )
                .await;
            if run.succeeded() {
                parse_bottle_processes(&run.stdout, &bottle_dir.to_string_lossy())
            } else {
                Vec::new()
            }
        })
    }

    fn end_stage_session(&self, target: BottleTarget) -> BoxFuture<()> {
        let bottle = self.bottle.clone();
        let facts = (self.facts)();
        let shutdown = bottle.shutdown.clone();
        Box::pin(async move {
            // The session end is blocking engine work (`wineserver -k` and the reap), so it runs on a blocking thread, and
            // holds a registrant for exactly that long.
            let _registrant = shutdown.register(PORT_REGISTRANT);
            let run = tokio::task::spawn_blocking(move || {
                let runner = target
                    .runner_bin_dir
                    .as_deref()
                    .map(|dir| dir.to_string_lossy().into_owned());
                end_session_with(
                    &bottle,
                    &target.app_id,
                    Some(&target.bottle_name),
                    &facts,
                    runner.as_deref(),
                    END_SESSION_MS,
                )
            });
            // Best effort: whatever the kill answered, the stage's retry goes on.
            let _ = run.await;
        })
    }
}

/// What a depot select answers when the install context is not installed yet.
fn select_not_ready() -> Value {
    json!({ "status": "error", "files": [], "error": gamelib_steaminstall::ops::NOT_READY })
}

/// The install-crate context the shell hands the depot at every call (`None` before the boot).
type InstallCtxProvider = Box<dyn Fn() -> Option<InstallCtx> + Send + Sync>;

/// [`DepotSelectPort`] over `gamelib_steaminstall::bridge_ops::select_files_with`, called in process: no rustInvoke hop, and
/// the install crate holds its own `steaminstall` registrant, its lease and its shutdown watch. A `steambridge-drm` registrant
/// is held here too, for exactly the call. The select is blocking work, so it runs on a blocking thread; the caller's cancel
/// and the app's shutdown token each cancel the install crate's own token, so the job stops and the call answers
/// `cancelled` (T-97.1-29, T-97.1-30).
pub struct ProdDepotSelect {
    ctx: InstallCtxProvider,
    shutdown: Shutdown,
}

impl ProdDepotSelect {
    pub fn new(
        ctx: impl Fn() -> Option<InstallCtx> + Send + Sync + 'static,
        shutdown: Shutdown,
    ) -> ProdDepotSelect {
        ProdDepotSelect {
            ctx: Box::new(ctx),
            shutdown,
        }
    }
}

impl DepotSelectPort for ProdDepotSelect {
    fn select_files(&self, args: SelectFilesArgs, cancel: CancellationToken) -> BoxFuture<Value> {
        let ctx = (self.ctx)();
        let shutdown = self.shutdown.clone();
        Box::pin(async move {
            let Some(ctx) = ctx else {
                return select_not_ready();
            };
            let _registrant = shutdown.register(PORT_REGISTRANT);
            let quit = shutdown.token();
            let job = CancelToken::new();
            let mut worker = {
                let job = job.clone();
                tokio::task::spawn_blocking(move || {
                    select_files_with(&ctx, &args, &job, &random_job_id)
                })
            };
            let joined = tokio::select! {
                out = &mut worker => out,
                () = cancel.cancelled() => {
                    job.cancel();
                    worker.await
                }
                () = quit.cancelled() => {
                    job.cancel();
                    worker.await
                }
            };
            joined.unwrap_or_else(|_| select_not_ready())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTTLE: &str = "/h/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-1";

    fn ps(lines: &[&str]) -> String {
        lines.join("\n")
    }

    #[test]
    fn a_bottle_process_is_listed_by_pid_cpu_and_the_name_cut_at_its_exe() {
        let out = ps(&[
            "  11  97.5 /cx/bin/wineserver -p0 --foreground",
            &format!(
                " 12   0.0 /cx/bin/wine64 {BOTTLE}/drive_c/Program Files (x86)/Steam/steam.exe -silent"
            ),
            &format!(" 13 0.3 {BOTTLE}/../x/winedevice.exe --id 0"),
            " 14 0.0 /usr/bin/other --nothing",
            "garbage",
            &format!(" 15 1.0 /cx/bin/wine {BOTTLE}"),
            " 16 0.0 /g/steam-bridge/drm/runners/crossover-26.3.0/bin/wineserver -k",
            &format!(" x 0.0 {BOTTLE}/a.exe"),
        ]);
        assert_eq!(
            parse_bottle_processes(&out, BOTTLE),
            [
                // No `.exe` anywhere in the command: the first wine-named run, cut at its start.
                "12:0.0:steam.exe".to_string(),
                "13:0.3:winedevice.exe".to_string(),
                "15:1.0:wine".to_string(),
                "16:0.0:wineserver".to_string(),
            ]
        );
    }

    #[test]
    fn a_line_that_does_not_name_the_bottle_or_the_runners_is_not_listed() {
        let out = ps(&[
            "  1 0.0 /sbin/launchd",
            "  2 0.0 /cx/bin/wineserver -p0",
            &format!("  3 0.0 /elsewhere/GameLibSteamBridge-2/wine64 {BOTTLE}x"),
        ]);
        // Only the third mentions the bottle's path (as a prefix of another name, as the text match does).
        assert_eq!(parse_bottle_processes(&out, BOTTLE), ["3:0.0:wine64"]);
    }

    #[test]
    fn the_exe_name_is_the_first_segment_holding_dot_exe_before_white_space() {
        assert_eq!(exe_name("/a/b/Some Game.exe -x"), Some("Some Game.exe"));
        assert_eq!(exe_name("C:\\Games\\Game.EXE"), Some("Game.EXE"));
        assert_eq!(exe_name("/a/x.exe.bak /b/y.exe"), Some("y.exe"));
        assert_eq!(exe_name("/a/.exe"), None);
        assert_eq!(exe_name("/a/b.exes"), None);
        assert_eq!(exe_name("wine"), None);
    }

    #[test]
    fn the_wine_name_is_the_first_whitespace_bounded_run_holding_wine() {
        assert_eq!(wine_name("/cx/bin/wineserver -k"), Some("wineserver"));
        assert_eq!(wine_name("/cx/Wine64 x"), Some("Wine64"));
        assert_eq!(wine_name("/cx/bin/steam"), None);
        // A run that ends at a separator is not followed by white space.
        assert_eq!(wine_name("/cx/wine/bin"), None);
    }
}

#[cfg(test)]
mod prod_tests {
    use std::sync::Mutex;

    use super::*;
    use crate::clone::ports::ToolRun;
    use crate::ports::BridgeEngine;

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
    }

    fn target(dir: &std::path::Path, runner: Option<PathBuf>) -> BottleTarget {
        BottleTarget {
            app_id: "1".to_string(),
            bottle_name: "GameLibSteamBridge-1".to_string(),
            bottle_dir: dir.to_path_buf(),
            settings: Value::Null,
            runner_bin_dir: runner,
        }
    }

    #[test]
    fn a_wine_port_with_no_context_runs_nothing_and_holds_nothing() {
        let shutdown = Shutdown::new();
        let port = ProdWineReg::new(|| None, WineHost::default, shutdown.clone());
        let answer = runtime().block_on(port.reg_add(
            target(std::path::Path::new("/b"), None),
            vec!["reg".into()],
            1000,
        ));
        assert_eq!(
            answer,
            RegAddOutcome::Done {
                code: None,
                stderr: NOT_READY.to_string(),
                output: String::new()
            }
        );
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    #[test]
    fn a_depot_port_with_no_context_answers_not_ready_and_holds_nothing() {
        let shutdown = Shutdown::new();
        let port = ProdDepotSelect::new(|| None, shutdown.clone());
        let args: SelectFilesArgs = serde_json::from_value(json!({
            "appId": "1",
            "opts": { "os": "windows", "targetSteamappsDir": "/s", "installdir": "G" },
            "selectPaths": ["a.dll"],
        }))
        .unwrap();
        let answer = runtime().block_on(port.select_files(args, CancellationToken::new()));
        assert_eq!(answer["status"], "error");
        assert_eq!(answer["files"], json!([]));
        assert_eq!(answer["error"], gamelib_steaminstall::ops::NOT_READY);
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    /// A tool port that answers one canned `ps` and notes what it was asked.
    struct Ps {
        run: ToolRun,
        asked: Mutex<Vec<(String, Vec<String>, u64)>>,
    }

    impl RunToolPort for Ps {
        fn run(
            &self,
            tool: &str,
            args: Vec<String>,
            timeout_ms: u64,
            _: Option<String>,
        ) -> BoxFuture<ToolRun> {
            self.asked
                .lock()
                .unwrap()
                .push((tool.to_string(), args, timeout_ms));
            let run = self.run.clone();
            Box::pin(async move { run })
        }
    }

    /// An engine that notes every op it is asked, answering a CrossOver bin directory and a kill that ran.
    struct Engine(Mutex<Vec<(String, Value)>>);

    impl BridgeEngine for Engine {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            self.0.lock().unwrap().push((op.to_string(), args));
            Ok(match op {
                "engine_cx_resolve_bin_dir" => json!("/cx/bin"),
                "engine_bottle_kill_wineserver" => json!(true),
                _ => Value::Null,
            })
        }
    }

    fn proc_port(
        tools: Arc<dyn RunToolPort>,
        home: &std::path::Path,
    ) -> (ProdBottleProc, Arc<Engine>) {
        let engine = Arc::new(Engine(Mutex::new(Vec::new())));
        let bottle = BottleCtx::new(engine.clone(), home.to_path_buf(), Shutdown::new());
        (
            ProdBottleProc::new(tools, bottle, BottleFacts::default),
            engine,
        )
    }

    #[test]
    fn the_listing_runs_ps_through_the_tool_port_with_its_three_second_bound() {
        let tools = Arc::new(Ps {
            run: ToolRun::done(
                "  7 1.5 /cx/wine64 /b/GameLibSteamBridge-1/x.exe\n  8 0.0 /sbin/launchd\n",
            ),
            asked: Mutex::new(Vec::new()),
        });
        let (port, _) = proc_port(tools.clone(), std::path::Path::new("/h"));
        let listed = runtime()
            .block_on(port.list_bottle_processes(PathBuf::from("/b/GameLibSteamBridge-1")));
        assert_eq!(listed, ["7:1.5:x.exe"]);
        let asked = tools.asked.lock().unwrap();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].0, "/bin/ps");
        assert_eq!(asked[0].1, ["-axww", "-o", "pid=,pcpu=,command="]);
        assert_eq!(asked[0].2, 3000);
    }

    #[test]
    fn a_listing_that_failed_is_an_empty_list() {
        let tools = Arc::new(Ps {
            run: ToolRun {
                code: Some(1),
                ..ToolRun::default()
            },
            asked: Mutex::new(Vec::new()),
        });
        let (port, _) = proc_port(tools, std::path::Path::new("/h"));
        assert!(runtime()
            .block_on(port.list_bottle_processes(PathBuf::from("/b")))
            .is_empty());
    }

    #[test]
    fn the_stage_session_end_kills_only_the_apps_own_bottle_with_the_runners_wineserver() {
        let home = tempfile::tempdir().unwrap();
        let bottle =
            gamelib_steaminstall::bridge_facts::bottle_dir(home.path(), "GameLibSteamBridge-1");
        std::fs::create_dir_all(&bottle).unwrap();
        let tools = Arc::new(Ps {
            run: ToolRun::done(""),
            asked: Mutex::new(Vec::new()),
        });
        let (port, engine) = proc_port(tools, home.path());
        runtime().block_on(port.end_stage_session(target(
            &bottle,
            Some(PathBuf::from(
                "/g/steam-bridge/drm/runners/crossover-26.3.0/bin",
            )),
        )));
        let ops = engine.0.lock().unwrap();
        let kinds: Vec<&str> = ops.iter().map(|(op, _)| op.as_str()).collect();
        // The runner's own wineserver is the choice, so CrossOver's is never resolved; then the reap.
        assert_eq!(
            kinds,
            [
                "engine_bottle_kill_wineserver",
                "engine_bottle_reap_survivors"
            ]
        );
        for (_, args) in ops.iter() {
            assert_eq!(args["bottleName"], "GameLibSteamBridge-1");
        }
        assert_eq!(
            ops[0].1["wineserverBin"],
            "/g/steam-bridge/drm/runners/crossover-26.3.0/bin/wineserver"
        );
    }

    #[test]
    fn the_stage_session_end_refuses_a_bottle_that_is_not_the_apps_own() {
        let home = tempfile::tempdir().unwrap();
        let other =
            gamelib_steaminstall::bridge_facts::bottle_dir(home.path(), "GameLibSteamBridge-2");
        std::fs::create_dir_all(&other).unwrap();
        let tools = Arc::new(Ps {
            run: ToolRun::done(""),
            asked: Mutex::new(Vec::new()),
        });
        let (port, engine) = proc_port(tools, home.path());
        // App 1's target naming app 2's bottle: the session end refuses before any engine call.
        let mut foreign = target(&other, None);
        foreign.bottle_name = "GameLibSteamBridge-2".to_string();
        runtime().block_on(port.end_stage_session(foreign));
        assert!(engine.0.lock().unwrap().is_empty());
    }
}
