//! The clone core's one effect port: the five allowlisted tools (`runTool.ts`, Phase 97.1-04).
//!
//! Everything the clone core runs as a child (`cp`, `xattr`, `codesign`, `plutil`, `ps`) goes through [`RunToolPort`], and
//! the production fill [`ProdRunTool`] is gamelib-engine's `run_tool`: the isolated eight-variable profile, empty stdin, the
//! 1 MiB output cap and the allowlist of exactly those five programs (T-97.1-12). Nothing in `clone/` spawns a process of
//! its own, and `ALLOWED_TOOLS` is not widened: `pgrep` has its own port (97.1-09).
//!
//! A tool run never fails: a program that did not run, one that was killed at its timeout and one that was cancelled are
//! each a [`ToolRun`] with the fact in its fields, as `run_tool` answers them.

use std::sync::Arc;

use gamelib_core::process::BoxFuture;
use gamelib_engine::crossover::run_tool::{run_tool, RunToolArgs};
use gamelib_engine::ctx::EngineCtx;

/// What one tool run answered (`RunToolResult`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolRun {
    /// The exit code; `None` when the program did not run, was killed by a signal, timed out or was cancelled.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub aborted: bool,
    /// `run_tool` refused the run (a program off the allowlist, or a bad cancel id): nothing was spawned.
    pub refused: bool,
}

impl ToolRun {
    /// A run that exited 0 with `stdout`.
    pub fn done(stdout: &str) -> ToolRun {
        ToolRun {
            code: Some(0),
            stdout: stdout.to_string(),
            ..ToolRun::default()
        }
    }

    /// Whether the run exited 0 within its timeout and was not cancelled (the TypeScript's
    /// `code === 0 && !timedOut && !aborted`).
    pub fn succeeded(&self) -> bool {
        self.code == Some(0) && !self.timed_out && !self.aborted
    }
}

/// The tool runner the clone core runs its five programs through.
pub trait RunToolPort: Send + Sync {
    /// Runs `tool` (an absolute path, one of the five) with `args` for at most `timeout_ms`. `cancel_id` names the run so
    /// a shutdown can cancel it (`drm-runner-clone:<build>` for the long `cp`).
    fn run(
        &self,
        tool: &str,
        args: Vec<String>,
        timeout_ms: u64,
        cancel_id: Option<String>,
    ) -> BoxFuture<ToolRun>;

    /// Cancels the run that was started with `cancel_id` (the long `cp` of a clone): the run ends as a [`ToolRun`] with
    /// `aborted` set. A no-op for an id nothing is running under. The default does nothing, for a port that cannot cancel.
    fn cancel(&self, _cancel_id: &str) {}
}

/// The id the engine's registry knows a logical cancel id by. The engine accepts 1 to 64 of `[A-Za-z0-9_-]`
/// (`Cancels::is_valid_id`); the clone core names its runs `drm-runner-clone:<build>` and `overlay-runner-clone:<build>`,
/// which the engine would refuse as written, so the two characters a build adds (`:` and `.`) read as `_`. Nothing else is
/// rewritten: an id that is otherwise invalid is still refused by the engine.
pub fn engine_cancel_id(logical: &str) -> String {
    logical.replace([':', '.'], "_")
}

/// The production tool runner: `gamelib_engine::crossover::run_tool::run_tool` over the engine's context, so every child
/// is spawned through the engine's `SpecRunner` (gamelib-proc's helper class in the app).
#[derive(Clone)]
pub struct ProdRunTool {
    ctx: Arc<EngineCtx>,
}

impl ProdRunTool {
    pub fn new(ctx: Arc<EngineCtx>) -> ProdRunTool {
        ProdRunTool { ctx }
    }
}

impl RunToolPort for ProdRunTool {
    fn run(
        &self,
        tool: &str,
        args: Vec<String>,
        timeout_ms: u64,
        cancel_id: Option<String>,
    ) -> BoxFuture<ToolRun> {
        let ctx = Arc::clone(&self.ctx);
        let tool = tool.to_string();
        let cancel_id = cancel_id.map(|id| engine_cancel_id(&id));
        Box::pin(async move {
            let result = run_tool(
                &ctx,
                RunToolArgs {
                    tool,
                    args,
                    timeout_ms,
                    cancel_id,
                },
            )
            .await;
            // `run_tool` words a refusal in `stderr` and spawns nothing; those two refusals are the only way a result
            // with no code, no timeout and no cancel carries one of them.
            let refused = result.code.is_none()
                && !result.timed_out
                && !result.aborted
                && (result.stderr.starts_with("tool not allowed: ")
                    || result.stderr == "invalid cancel id");
            ToolRun {
                code: result.code,
                stdout: result.stdout,
                stderr: result.stderr,
                timed_out: result.timed_out,
                aborted: result.aborted,
                refused,
            }
        })
    }

    fn cancel(&self, cancel_id: &str) {
        self.ctx.cancels.cancel(&engine_cancel_id(cancel_id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_logical_cancel_id_becomes_one_the_engine_accepts() {
        use gamelib_engine::ctx::Cancels;
        for logical in [
            "drm-runner-clone:26.3.0.39832",
            "overlay-runner-clone:26.3.0.39832",
        ] {
            let id = engine_cancel_id(logical);
            assert!(Cancels::is_valid_id(&id), "{id}");
        }
        assert_eq!(
            engine_cancel_id("drm-runner-clone:26.3.0.39832"),
            "drm-runner-clone_26_3_0_39832"
        );
        // Nothing else is rewritten: an invalid id stays invalid and the engine still refuses it.
        assert!(!Cancels::is_valid_id(&engine_cancel_id("not a valid id!")));
        assert!(!Cancels::is_valid_id(&engine_cancel_id(&"x".repeat(100))));
    }

    #[test]
    fn a_run_succeeds_only_on_a_clean_exit_zero() {
        assert!(ToolRun::done("x").succeeded());
        assert!(!ToolRun::default().succeeded());
        let timed_out = ToolRun {
            code: Some(0),
            timed_out: true,
            ..ToolRun::default()
        };
        assert!(!timed_out.succeeded());
        let aborted = ToolRun {
            code: Some(0),
            aborted: true,
            ..ToolRun::default()
        };
        assert!(!aborted.succeeded());
        let failed = ToolRun {
            code: Some(1),
            ..ToolRun::default()
        };
        assert!(!failed.succeeded());
    }
}
