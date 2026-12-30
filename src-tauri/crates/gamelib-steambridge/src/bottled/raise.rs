//! The bottled window raise loop (96.3-04, STM-04; the TypeScript is `raiseLoop`, `raiseBottledGameWindow` and
//! `raiseInstallerWindow` in `bottledSteam.ts`): after a bottled Steam launch (or install) the window that matters is
//! owned by a separate, unbundled Wine process that macOS focus-stealing protection leaves behind GameLib, so a short
//! poll runs an AppleScript that raises it through System Events.
//!
//! **The loop.** On macOS only: up to [`ROUNDS`] rounds, each a [`WAIT_MS`] wait and then one script run. The script
//! answers `<name> pid=<n>` for the process it raised or `none`; an empty or `none` answer, and a port failure, are a
//! miss. After a hit the loop waits [`SETTLE_MS`] and runs the script once more (the splash to main-window change). Every
//! step is best effort: nothing here can fail a launch.
//!
//! **GameLib is never hidden (quick 261229-v7o).** The TypeScript gave up after twelve misses and hid GameLib, about when
//! "Waiting for Steam" appears and seconds before any game window: neither GameLib nor the game was in front. The loop now
//! looks for longer instead. Past [`FIRST_ROUNDS`] it goes on with the caller's [`Late`] script, and only while the caller
//! still wants a window: a Play's also raises a Steam window (a sign-in or a question the launch is stuck on), which the
//! hide used to uncover. The game's own window is raised by the process monitor at its first match as well.
//!
//! **The scripts are constants (T-96.3-09).** [`GAME_WINDOW_SCRIPT`] and [`INSTALLER_SCRIPT`] are compile-time text,
//! byte-equal to the scripts the TypeScript built (the process-name lists are written into them);
//! [`GAME_OR_STEAM_WINDOW_SCRIPT`] is GameLib's own. No process name, path
//! or other value read at run time is ever formatted into a script: `raise_loop` takes a `&'static str` for exactly that
//! reason, and `System Events` acts on any visible process, so a script built from data would be an injection surface.
//!
//! **Exit (T-96.3-11, the Rust shutdown contract).** The loop is one task on the session runtime holding a
//! `steambridge-bottled-raise` registrant for exactly as long as it runs. Every wait and every script run races the
//! loop's own token, a child of the shutdown token: a quit cancels it through the parent, so the loop ends at once with
//! no further call and the registrant drops with it. A caller whose launch failed or was abandoned cancels the same
//! token (96.3 review WR-02), so nothing is raised for a launch that did not happen. The TypeScript's
//! `cancelRaiseLoops` had no production caller and is not ported (96.3 OD-A).
//!
//! Secret hygiene (T-28-04): a log line names the context word and the outcome, never the script's answer.

use std::sync::Arc;
use std::time::Duration;

use tokio_util::sync::CancellationToken;

use super::{BottledCtx, ScriptRaiser};
use crate::session::SessionCtx;

/// How many rounds run the caller's first script (the TypeScript's `attempt < 12`), about 18 s.
pub const FIRST_ROUNDS: u32 = 12;
/// How many rounds the loop makes in all before it gives up, about two minutes.
pub const ROUNDS: u32 = 80;
/// The wait before each round, in milliseconds.
pub const WAIT_MS: u64 = 1_500;
/// The wait before the one re-raise after a hit, in milliseconds.
pub const SETTLE_MS: u64 = 2_500;

/// The registrant the loop holds while it runs.
pub const REGISTRANT_NAME: &str = "steambridge-bottled-raise";

/// GAP-17-LAUNCH-FOCUS: raises the first visible `.exe` process that is not one of Steam's own client or helper
/// processes, i.e. the launched game itself. The TypeScript's `raiseBottledGameWindow` script, lines joined with `\n`.
pub const GAME_WINDOW_SCRIPT: &str = concat!(
    "tell application \"System Events\"\n",
    "set steamNames to {\"steam.exe\", \"steamwebhelper.exe\", \"SteamSetup.exe\", \"GameOverlayUI.exe\"}\n",
    "set procs to (every process whose visible is true and name ends with \".exe\")\n",
    "repeat with p in procs\n",
    "  if (name of p) is not in steamNames then\n",
    "    set frontmost of p to true\n",
    "    return (name of p) & \" pid=\" & (unix id of p)\n",
    "  end if\n",
    "end repeat\n",
    "return \"none\"\n",
    "end tell"
);

/// GAP 5: raises the first visible bottled-Steam installer process (`SteamSetup.exe`, or the bottled `steam.exe` for a
/// per-game install), never the native client. No production caller since the setup's installer runs silently (quick
/// 261230-bsh): the goldens replay the recorded raises through it. Never the native macOS Steam client. The TypeScript's `raiseInstallerWindow`
/// script, lines joined with `\n`.
pub const INSTALLER_SCRIPT: &str = concat!(
    "tell application \"System Events\"\n",
    "set procs to (every process whose visible is true and (name is \"SteamSetup.exe\" or name is \"steam.exe\"))\n",
    "if procs is {} then return \"none\"\n",
    "set p to item 1 of procs\n",
    "set frontmost of p to true\n",
    "return (name of p) & \" pid=\" & (unix id of p)\n",
    "end tell"
);

/// The late script of a Play (quick 261229-v7o): the launched game first, as [`GAME_WINDOW_SCRIPT`], else a bottled Steam
/// process that has a window open. The window count matters: a `-silent` Steam that shows nothing must not take the front
/// from GameLib. A count macOS refuses (no Accessibility consent) reads as no window.
pub const GAME_OR_STEAM_WINDOW_SCRIPT: &str = concat!(
    "tell application \"System Events\"\n",
    "set steamNames to {\"steam.exe\", \"steamwebhelper.exe\", \"SteamSetup.exe\", \"GameOverlayUI.exe\"}\n",
    "set procs to (every process whose visible is true and name ends with \".exe\")\n",
    "repeat with p in procs\n",
    "  if (name of p) is not in steamNames then\n",
    "    set frontmost of p to true\n",
    "    return (name of p) & \" pid=\" & (unix id of p)\n",
    "  end if\n",
    "end repeat\n",
    "repeat with p in procs\n",
    "  if (name of p) is in {\"steam.exe\", \"steamwebhelper.exe\"} then\n",
    "    set windowCount to 0\n",
    "    try\n",
    "      set windowCount to count of windows of p\n",
    "    end try\n",
    "    if windowCount > 0 then\n",
    "      set frontmost of p to true\n",
    "      return (name of p) & \" pid=\" & (unix id of p)\n",
    "    end if\n",
    "  end if\n",
    "end repeat\n",
    "return \"none\"\n",
    "end tell"
);

/// The sign-in window of the setup's first run (quick 261230-bsh). The window belongs to `steamwebhelper.exe`, Steam's
/// browser process, so that one is looked for first and `steam.exe` stands in for it.
pub const SIGN_IN_SCRIPT: &str = concat!(
    "tell application \"System Events\"\n",
    "repeat with steamName in {\"steamwebhelper.exe\", \"steam.exe\"}\n",
    "  set procs to (every process whose visible is true and name is (steamName as text))\n",
    "  if procs is not {} then\n",
    "    set p to item 1 of procs\n",
    "    set frontmost of p to true\n",
    "    return (name of p) & \" pid=\" & (unix id of p)\n",
    "  end if\n",
    "end repeat\n",
    "return \"none\"\n",
    "end tell"
);

/// What the loop does past [`FIRST_ROUNDS`].
pub struct Late {
    /// The script of the later rounds.
    pub script: &'static str,
    /// Asked before each later run: `false` ends the loop.
    pub wanted: Box<dyn Fn() -> bool + Send + Sync>,
}

impl Late {
    /// The same script to the last round.
    pub fn same(script: &'static str) -> Late {
        Late {
            script,
            wanted: Box::new(|| true),
        }
    }
}

/// Starts the raise loop for `script` as one task on the session runtime and returns at once. Nothing starts off macOS,
/// while the app is quitting, or when no runtime could be built. `context` is a word for the log (`launch`, `install`).
///
/// `script` is `&'static` on purpose: only a constant of this module reaches `osascript` (T-96.3-09).
///
/// Returns the loop's own cancel, a child of the shutdown token (96.3 review WR-02). A caller whose launch failed or
/// was abandoned cancels it: the loop then ends with nothing further run. A quit still ends the loop
/// through the parent. The cancel of a loop that never started is harmless.
pub fn raise_loop(
    session: &SessionCtx,
    bottled: &BottledCtx,
    context: &str,
    script: &'static str,
    late: Late,
) -> CancellationToken {
    let token = session.shutdown.token().child_token();
    if session.platform != "darwin" {
        return token;
    }
    if token.is_cancelled() {
        return token;
    }
    let Some(tasks) = session.tasks() else {
        log::warn!(
            "Steam bottled: raise [{context}]: the session runtime is unavailable, nothing raised"
        );
        return token;
    };
    // Taken before the task starts, so a quit that begins right after finds the loop and waits for it.
    let registrant = session.shutdown.register(REGISTRANT_NAME);
    let raiser = bottled.script_raiser.clone();
    let context = context.to_string();
    let cancel = token.clone();
    tasks.spawn(async move {
        let _registrant = registrant;
        run(raiser, cancel, &context, script, late).await;
    });
    token
}

/// One wait that ends early on the cancel: `false` when the cancel won.
async fn wait(cancel: &CancellationToken, ms: u64) -> bool {
    cancel
        .run_until_cancelled(tokio::time::sleep(Duration::from_millis(ms)))
        .await
        .is_some()
}

/// One script run: `Some(answer)` for a hit, `None` for a miss (empty, `none`, or a port failure). `Err(())` when the
/// cancel won while the script was running.
async fn try_raise(
    raiser: &Arc<dyn ScriptRaiser>,
    cancel: &CancellationToken,
    context: &str,
    script: &'static str,
) -> Result<Option<String>, ()> {
    let Some(answer) = cancel.run_until_cancelled(raiser.run(script)).await else {
        return Err(());
    };
    match answer {
        Ok(out) => {
            let out = out.trim();
            Ok((!out.is_empty() && out != "none").then(|| out.to_string()))
        }
        Err(_) => {
            // The port's word is fixed text, but a log names the outcome only.
            log::warn!("Steam bottled: raise [{context}]: the script run failed");
            Ok(None)
        }
    }
}

/// The loop itself. Returns at the first cancel, or once the late rounds are not wanted, with nothing further called.
async fn run(
    raiser: Arc<dyn ScriptRaiser>,
    cancel: CancellationToken,
    context: &str,
    first: &'static str,
    late: Late,
) {
    for round in 0..ROUNDS {
        if !wait(&cancel, WAIT_MS).await {
            return;
        }
        let is_late = round >= FIRST_ROUNDS;
        if is_late && !(late.wanted)() {
            return;
        }
        let script = if is_late { late.script } else { first };
        match try_raise(&raiser, &cancel, context, script).await {
            Err(()) => return,
            Ok(None) => {}
            Ok(Some(_)) => {
                log::info!("Steam bottled: raise [{context}]: raised to front");
                // Re-raise once after the window settles (splash to main window).
                if wait(&cancel, SETTLE_MS).await && (!is_late || (late.wanted)()) {
                    let _ = try_raise(&raiser, &cancel, context, script).await;
                }
                return;
            }
        }
    }
    log::warn!(
        "Steam bottled: raise [{context}]: no matching window within ~2 min, nothing raised"
    );
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    use gamelib_core::process::BoxFuture;
    use gamelib_core::shutdown::Shutdown;
    use serde_json::Value;
    use tokio::time::Instant;

    use super::*;

    /// A raiser answering from a script, recording each call's virtual time.
    struct Scripted {
        t0: Instant,
        answers: Mutex<VecDeque<Result<String, String>>>,
        calls: Mutex<Vec<(u64, String)>>,
    }

    impl Scripted {
        fn new(answers: &[Result<&str, &str>]) -> Arc<Scripted> {
            Arc::new(Scripted {
                t0: Instant::now(),
                answers: Mutex::new(
                    answers
                        .iter()
                        .map(|a| match a {
                            Ok(t) => Ok((*t).to_string()),
                            Err(t) => Err((*t).to_string()),
                        })
                        .collect(),
                ),
                calls: Mutex::new(Vec::new()),
            })
        }

        fn at(&self) -> u64 {
            u64::try_from(self.t0.elapsed().as_millis()).unwrap_or(u64::MAX)
        }

        fn call_times(&self) -> Vec<u64> {
            self.calls.lock().unwrap().iter().map(|(t, _)| *t).collect()
        }
    }

    impl ScriptRaiser for Scripted {
        fn run(&self, script: &str) -> BoxFuture<Result<String, String>> {
            self.calls
                .lock()
                .unwrap()
                .push((self.at(), script.to_string()));
            let answer = self
                .answers
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Ok("none".to_string()));
            Box::pin(async move { answer })
        }
    }

    fn contexts(
        platform: &'static str,
        raiser: Arc<Scripted>,
    ) -> (Arc<SessionCtx>, BottledCtx, Shutdown) {
        let shutdown = Shutdown::new();
        let session = Arc::new(
            SessionCtx::new(shutdown.clone())
                .with_platform(platform)
                .with_task_handle(tokio::runtime::Handle::current()),
        );
        let bottled =
            BottledCtx::new(shutdown.clone(), PathBuf::from("/home")).with_script_raiser(raiser);
        (session, bottled, shutdown)
    }

    async fn settle() {
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
    }

    async fn tick(ms: u64) {
        tokio::time::advance(Duration::from_millis(ms)).await;
        settle().await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_hit_re_raises_once_after_the_settle() {
        let raiser = Scripted::new(&[Ok("none"), Ok("Game.exe pid=4242"), Ok("Game.exe pid=4242")]);
        let (session, bottled, shutdown) = contexts("darwin", raiser.clone());
        raise_loop(
            &session,
            &bottled,
            "launch",
            GAME_WINDOW_SCRIPT,
            Late::same(GAME_WINDOW_SCRIPT),
        );
        settle().await;
        assert!(
            raiser.call_times().is_empty(),
            "nothing runs before the first wait"
        );
        tick(1_500).await;
        tick(1_500).await;
        assert_eq!(raiser.call_times(), vec![1_500, 3_000]);
        tick(2_500).await;
        assert_eq!(raiser.call_times(), vec![1_500, 3_000, 5_500]);
        tick(30_000).await;
        assert_eq!(
            raiser.call_times().len(),
            3,
            "no fourth run after the re-raise"
        );
        assert_eq!(
            shutdown.drain(Duration::ZERO),
            Vec::<&str>::new(),
            "the registrant dropped with the loop"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn misses_and_port_errors_keep_the_loop_looking_until_the_last_round() {
        let raiser = Scripted::new(&[Err("osascript-failed"), Ok(""), Ok("  none\n")]);
        let (session, bottled, shutdown) = contexts("darwin", raiser.clone());
        raise_loop(
            &session,
            &bottled,
            "install",
            INSTALLER_SCRIPT,
            Late::same(INSTALLER_SCRIPT),
        );
        settle().await;
        for _ in 0..ROUNDS + 10 {
            tick(WAIT_MS).await;
        }
        let expected: Vec<u64> = (1..=u64::from(ROUNDS)).map(|n| n * WAIT_MS).collect();
        assert_eq!(raiser.call_times(), expected);
        assert_eq!(shutdown.drain(Duration::ZERO), Vec::<&str>::new());
    }

    /// A Play's late half: `wanted` reads the flag.
    fn late_play(wanted: &Arc<AtomicBool>) -> Late {
        let wanted = wanted.clone();
        Late {
            script: GAME_OR_STEAM_WINDOW_SCRIPT,
            wanted: Box::new(move || wanted.load(Ordering::SeqCst)),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn past_the_first_rounds_the_late_script_runs_and_its_hit_ends_the_loop() {
        let mut answers = vec![Ok("none"); 13];
        answers.extend([Ok("steamwebhelper.exe pid=9"); 2]);
        let raiser = Scripted::new(&answers);
        let (session, bottled, _shutdown) = contexts("darwin", raiser.clone());
        let wanted = Arc::new(AtomicBool::new(true));
        raise_loop(
            &session,
            &bottled,
            "launch",
            GAME_WINDOW_SCRIPT,
            late_play(&wanted),
        );
        settle().await;
        for _ in 0..14 {
            tick(WAIT_MS).await;
        }
        tick(SETTLE_MS).await;
        for _ in 0..20 {
            tick(WAIT_MS).await;
        }
        let calls = raiser.calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 15, "fourteen rounds and one re-raise");
        assert!(calls[..12].iter().all(|(_, s)| s == GAME_WINDOW_SCRIPT));
        assert!(calls[12..]
            .iter()
            .all(|(_, s)| s == GAME_OR_STEAM_WINDOW_SCRIPT));
    }

    #[tokio::test(start_paused = true)]
    async fn the_late_rounds_end_once_they_are_not_wanted() {
        let raiser = Scripted::new(&[]);
        let (session, bottled, shutdown) = contexts("darwin", raiser.clone());
        let wanted = Arc::new(AtomicBool::new(false));
        raise_loop(
            &session,
            &bottled,
            "launch",
            GAME_WINDOW_SCRIPT,
            late_play(&wanted),
        );
        settle().await;
        for _ in 0..30 {
            tick(WAIT_MS).await;
        }
        assert_eq!(raiser.call_times().len(), 12, "the first rounds only");
        assert_eq!(shutdown.drain(Duration::ZERO), Vec::<&str>::new());
    }

    #[tokio::test(start_paused = true)]
    async fn a_cancel_during_any_wait_ends_the_loop_with_no_further_call() {
        // Before the first wait ends, between two rounds, and during the settle after a hit.
        for (steps, hit) in [(0_u64, false), (1, false), (2, true)] {
            let answers: Vec<Result<&str, &str>> = if hit {
                vec![Ok("none"), Ok("Game.exe pid=7"), Ok("Game.exe pid=7")]
            } else {
                Vec::new()
            };
            let raiser = Scripted::new(&answers);
            let (session, bottled, shutdown) = contexts("darwin", raiser.clone());
            raise_loop(
                &session,
                &bottled,
                "launch",
                GAME_WINDOW_SCRIPT,
                Late::same(GAME_WINDOW_SCRIPT),
            );
            settle().await;
            for _ in 0..steps {
                tick(1_500).await;
            }
            let before = raiser.call_times();
            let held = shutdown.drain(Duration::ZERO);
            assert_eq!(
                held,
                vec![REGISTRANT_NAME],
                "the loop held its registrant while it waited"
            );
            settle().await;
            tick(60_000).await;
            assert_eq!(raiser.call_times(), before, "no call after the cancel");
            assert_eq!(
                shutdown.drain(Duration::ZERO),
                Vec::<&str>::new(),
                "the loop dropped its registrant"
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_cancelled_loop_runs_nothing_further() {
        let raiser = Scripted::new(&[]);
        let (session, bottled, shutdown) = contexts("darwin", raiser.clone());
        let cancel = raise_loop(
            &session,
            &bottled,
            "launch",
            GAME_WINDOW_SCRIPT,
            Late::same(GAME_WINDOW_SCRIPT),
        );
        settle().await;
        tick(1_500).await;
        tick(1_500).await;
        assert_eq!(raiser.call_times(), vec![1_500, 3_000]);
        cancel.cancel();
        settle().await;
        tick(60_000).await;
        assert_eq!(raiser.call_times().len(), 2, "no run after the cancel");
        assert_eq!(
            shutdown.drain(Duration::ZERO),
            Vec::<&str>::new(),
            "the registrant dropped with the loop"
        );
    }

    /// A script run that never answers: the cancel still ends the loop.
    struct Hung;

    impl ScriptRaiser for Hung {
        fn run(&self, _script: &str) -> BoxFuture<Result<String, String>> {
            Box::pin(std::future::pending())
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_cancel_while_the_script_runs_ends_the_loop() {
        let shutdown = Shutdown::new();
        let session = Arc::new(
            SessionCtx::new(shutdown.clone())
                .with_platform("darwin")
                .with_task_handle(tokio::runtime::Handle::current()),
        );
        let bottled =
            BottledCtx::new(shutdown.clone(), PathBuf::new()).with_script_raiser(Arc::new(Hung));
        raise_loop(
            &session,
            &bottled,
            "launch",
            GAME_WINDOW_SCRIPT,
            Late::same(GAME_WINDOW_SCRIPT),
        );
        settle().await;
        tick(1_500).await;
        assert_eq!(shutdown.drain(Duration::ZERO), vec![REGISTRANT_NAME]);
        settle().await;
        assert_eq!(
            shutdown.drain(Duration::ZERO),
            Vec::<&str>::new(),
            "a hung script does not hold the exit"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_starts_off_macos_or_after_the_quit_began() {
        for platform in ["linux", "win32"] {
            let raiser = Scripted::new(&[]);
            let (session, bottled, shutdown) = contexts(platform, raiser.clone());
            raise_loop(
                &session,
                &bottled,
                "launch",
                GAME_WINDOW_SCRIPT,
                Late::same(GAME_WINDOW_SCRIPT),
            );
            tick(60_000).await;
            assert!(raiser.call_times().is_empty(), "{platform}: no run");
            assert_eq!(
                shutdown.drain(Duration::ZERO),
                Vec::<&str>::new(),
                "{platform}: no registrant"
            );
        }
        let raiser = Scripted::new(&[]);
        let (session, bottled, shutdown) = contexts("darwin", raiser.clone());
        shutdown.token().cancel();
        raise_loop(
            &session,
            &bottled,
            "launch",
            GAME_WINDOW_SCRIPT,
            Late::same(GAME_WINDOW_SCRIPT),
        );
        tick(60_000).await;
        assert!(raiser.call_times().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn the_loop_runs_the_script_it_was_handed_unchanged() {
        let raiser = Scripted::new(&[Ok("SteamSetup.exe pid=3100"), Ok("SteamSetup.exe pid=3100")]);
        let (session, bottled, _shutdown) = contexts("darwin", raiser.clone());
        raise_loop(
            &session,
            &bottled,
            "provision-SteamSetup",
            INSTALLER_SCRIPT,
            Late::same(INSTALLER_SCRIPT),
        );
        settle().await;
        tick(1_500).await;
        tick(2_500).await;
        let calls = raiser.calls.lock().unwrap().clone();
        assert_eq!(
            calls,
            vec![
                (1_500, INSTALLER_SCRIPT.to_string()),
                (4_000, INSTALLER_SCRIPT.to_string())
            ]
        );
    }

    /// The recorded script of the first event of a case's step `step` named `kind`.
    fn recorded_script(case: &str, step: usize) -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/golden/bottled_launch")
            .join(format!("bottled_launch--{case}.json"));
        let text = std::fs::read_to_string(&path).expect("the golden is readable");
        let value: Value = serde_json::from_str(&text).expect("the golden is JSON");
        value["steps"][step]["result"]["events"]
            .as_array()
            .expect("the events")
            .iter()
            .find(|e| e["kind"] == "osascript")
            .and_then(|e| e["detail"]["script"].as_str())
            .expect("the step recorded an osascript run")
            .to_string()
    }

    #[test]
    fn both_scripts_are_byte_equal_to_the_recorded_ones() {
        assert_eq!(
            GAME_WINDOW_SCRIPT,
            recorded_script("launch-plays-and-ends", 1)
        );
        assert_eq!(
            INSTALLER_SCRIPT,
            recorded_script("installer-raise-script", 1)
        );
    }

    #[test]
    fn no_script_is_built_from_data() {
        // T-96.3-09: the module's source holds no formatting macro that could put a run-time value into a script.
        let source = include_str!("raise.rs");
        let production = source
            .split("#[cfg(test)]")
            .next()
            .expect("the production half");
        let formats = ["format", "!("].concat();
        assert!(
            !production.contains(&formats),
            "raise.rs formats text at run time; a script must stay a constant"
        );
        let writes = ["write", "!("].concat();
        assert!(!production.contains(&writes));
    }
}
