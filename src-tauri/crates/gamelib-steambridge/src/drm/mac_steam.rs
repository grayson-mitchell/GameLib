//! The Mac Steam check of the DRM setup (`createIsMacSteamRunning` of `drmLaunchSetup.ts`, Phase 97.1-09).
//!
//! `pgrep -x steam_osx`: exit 0 means Mac Steam runs, exit 1 that it does not, and anything else (a timeout, a probe that
//! could not run, any other code) is an error the setup reads as "not running" with the error as its cause, as the TypeScript
//! did.
//!
//! **The sanctioned spawn.** The probe is a [`gamelib_proc::runner::ProcRunner::helper`] run (`SpawnClass::Helper`, labelled
//! [`PROBE_LABEL`]), so the child is registered with the exit path's `ChildSet` and ends with its bound or with GameLib.
//! `/usr/bin/pgrep` is deliberately not added to the engine's `run_tool` allowlist (`ALLOWED_TOOLS`): the allowlist is the
//! five programs the clone core runs, and a probe that needs no profile has no business widening it. Nothing here builds a
//! `Command` of its own.
//!
//! The answer is a fixed word on failure, never the child's output (T-28-04).

use std::sync::Arc;
use std::time::Duration;

use gamelib_core::process::{BoxFuture, ProcessRunner};
use gamelib_proc::runner::ProcRunner;

/// The label the probe's child is registered under.
pub const PROBE_LABEL: &str = "steambridge-steam-pgrep";

/// The program of the probe.
pub const PGREP: &str = "/usr/bin/pgrep";

/// The probe's argv (`pgrep -x steam_osx`): the exact name of Mac Steam's process.
pub const PGREP_ARGS: [&str; 2] = ["-x", "steam_osx"];

/// Whether Mac Steam runs.
pub trait MacSteamProbe: Send + Sync {
    /// `Ok(true)` when it runs, `Ok(false)` when it does not, `Err` (a fixed word) when the probe could not tell within
    /// `timeout`.
    fn is_running(&self, timeout: Duration) -> BoxFuture<Result<bool, &'static str>>;
}

/// [`MacSteamProbe`] over a helper-class process runner.
pub struct ProdMacSteamProbe {
    runner: Arc<dyn ProcessRunner>,
}

impl ProdMacSteamProbe {
    /// The production probe: `SpawnClass::Helper` through gamelib-proc, label [`PROBE_LABEL`]. Builds nothing until it runs.
    pub fn new() -> ProdMacSteamProbe {
        ProdMacSteamProbe {
            runner: Arc::new(ProcRunner::helper(PROBE_LABEL)),
        }
    }

    /// The probe over another runner (a test's recorder).
    pub fn with_runner(runner: Arc<dyn ProcessRunner>) -> ProdMacSteamProbe {
        ProdMacSteamProbe { runner }
    }
}

impl Default for ProdMacSteamProbe {
    fn default() -> Self {
        ProdMacSteamProbe::new()
    }
}

/// `pgrep`'s exit code read as the TypeScript read it: 0 running, 1 not running, `None` (a timeout or a probe that did not
/// run, which the runner cannot tell apart) and every other code an error.
pub fn read_pgrep_code(code: Option<i32>) -> Result<bool, &'static str> {
    match code {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        None => Err("pgrep did not answer"),
        Some(_) => Err("pgrep exited with an error"),
    }
}

impl MacSteamProbe for ProdMacSteamProbe {
    fn is_running(&self, timeout: Duration) -> BoxFuture<Result<bool, &'static str>> {
        let run = self.runner.run(
            PGREP,
            PGREP_ARGS.iter().map(|a| (*a).to_string()).collect(),
            timeout,
        );
        Box::pin(async move { read_pgrep_code(run.await.code) })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use gamelib_core::process::{RunOutput, StreamingChild};

    use super::*;

    /// Records each call and answers a scripted code.
    struct Recorder {
        code: Option<i32>,
        calls: Mutex<Vec<(String, Vec<String>, Duration)>>,
    }

    impl ProcessRunner for Recorder {
        fn run(&self, program: &str, argv: Vec<String>, timeout: Duration) -> BoxFuture<RunOutput> {
            self.calls
                .lock()
                .unwrap()
                .push((program.to_string(), argv, timeout));
            let code = self.code;
            Box::pin(async move {
                RunOutput {
                    code,
                    ..RunOutput::default()
                }
            })
        }

        fn spawn_streaming(
            &self,
            _program: &str,
            _argv: Vec<String>,
        ) -> std::io::Result<StreamingChild> {
            Err(std::io::Error::other("not used"))
        }
    }

    fn probe(code: Option<i32>) -> (ProdMacSteamProbe, Arc<Recorder>) {
        let recorder = Arc::new(Recorder {
            code,
            calls: Mutex::new(Vec::new()),
        });
        (ProdMacSteamProbe::with_runner(recorder.clone()), recorder)
    }

    #[tokio::test]
    async fn exit_zero_is_running_and_exit_one_is_not() {
        let (running, _) = probe(Some(0));
        assert_eq!(running.is_running(Duration::from_secs(5)).await, Ok(true));
        let (stopped, _) = probe(Some(1));
        assert_eq!(stopped.is_running(Duration::from_secs(5)).await, Ok(false));
    }

    #[tokio::test]
    async fn a_timeout_or_any_other_code_is_an_error_not_an_answer() {
        for code in [None, Some(2), Some(127), Some(-1)] {
            let (p, _) = probe(code);
            assert!(
                p.is_running(Duration::from_secs(5)).await.is_err(),
                "{code:?}"
            );
        }
    }

    #[tokio::test]
    async fn the_spawn_is_pgrep_dash_x_steam_osx_with_the_callers_bound() {
        let (p, recorder) = probe(Some(1));
        let _ = p.is_running(Duration::from_millis(5000)).await;
        let calls = recorder.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "/usr/bin/pgrep");
        assert_eq!(calls[0].1, ["-x", "steam_osx"]);
        assert_eq!(calls[0].2, Duration::from_millis(5000));
    }

    /// The production probe over the real `ProcRunner::helper`: pgrep is a read-only probe, so running it is harmless. It
    /// answers 0 or 1 (never an error) on a Mac.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn the_production_probe_answers_on_a_mac() {
        let answer = ProdMacSteamProbe::new()
            .is_running(Duration::from_secs(5))
            .await;
        assert!(answer.is_ok(), "{answer:?}");
    }
}
