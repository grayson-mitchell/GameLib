//! The first run of the bottled Steam client (quick 261230-bsh): what happens between a silent `SteamSetup.exe` and a
//! bottle a game can be played from.
//!
//! The installer leaves only Valve's small bootstrapper. Its first start downloads the real client (two passes, several
//! hundred MB, Steam restarting itself in between) and then asks for a sign-in. The setup used to stop at the installer,
//! so all of that landed on the first Play with nothing to show for it. Now the setup starts Steam itself ([`start`]) and
//! one task ([`watch`]) follows it to the end, publishing a [`FirstRun`] that `steamBottleStatus` hands to the setup notice.
//!
//! **What is read.** The bottle's own `bootstrap_log.txt` and `steamui_login.txt`, as bounded tails
//! ([`super::waiting::read_tail`]), lines stamped at or after this start only. [`classify`] is pure: tails in, a state out.
//!
//! **Steam is closed after the sign-in.** A running client does not notice a manifest GameLib writes, so a game installed
//! while it runs could not be started by `-applaunch`. Once `SetLoginState: Success` is logged the task asks the client to
//! exit with its own `-shutdown`, and the first Play starts one that is updated, signed in and reads the manifests. This
//! never stops the bottle (no `wineserver -k`), and it is skipped while a bottled game session is live.
//!
//! **It always ends.** A sign-in window the player closes ends as [`FirstRun::Skipped`] once the client has been gone for
//! [`GONE_CHECKS`] listings (Steam is away for a moment at each of its own restarts), and [`CAP`] bounds the whole watch.
//! Skipped is not a failure: Steam is installed, and the first Play finishes what is left.
//!
//! **The Rust shutdown contract.** Steam is a `SpawnClass::Game` spawn: the player may be typing into its window, so it
//! outlives GameLib. The task holds a [`REGISTRANT_NAME`] registrant and races every wait with the shutdown token, so a quit
//! ends it at once.
//!
//! Secret hygiene (T-28-04): a log line names a phase or a word, never a path, a log line of Steam's or an account.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gamelib_steaminstall::bridge_facts::bottle_dir;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::raise::{raise_loop, Late, SIGN_IN_SCRIPT};
use super::waiting::{
    latest_login_state, lines_at_or_after, log_paths, read_tail, LocalZone, CUTOFF_SLACK_MS,
    MAX_TAIL_BYTES,
};
use super::{facts, BottledCtx};
use crate::session::ports::{PidSink, WineLaunchSpec, WineSpawnClass};
use crate::session::registry::Generation;
use crate::session::SessionCtx;

/// The registrant the watch holds while it runs.
pub const REGISTRANT_NAME: &str = "steambridge-bottled-first-run";
/// The id Steam's start and close are tracked under. Not an appId of any game.
const SPAWN_ID: &str = "steam-bottle-first-run";
/// How often the logs are read.
const POLL: Duration = Duration::from_secs(1);
/// The client's presence is asked once in this many polls.
const LISTING_EVERY: u32 = 5;
/// How many listings in a row must miss the client before it counts as closed.
const GONE_CHECKS: u32 = 4;
/// The longest the watch runs in all.
const CAP: Duration = Duration::from_secs(30 * 60);
/// How long Steam is left alone after the sign-in, to write it to disk.
const SETTLE: Duration = Duration::from_secs(5);
/// How many polls the close waits for the client to be gone.
const CLOSE_POLLS: u32 = 30;

/// Where the setup stands, from the installer to a bottle that is ready to play from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstRun {
    /// The bottle is being made and `SteamSetup.exe` runs.
    Installing,
    /// Steam was started and has not said what it does yet.
    Starting,
    /// Steam updates itself: the percent of the current download, `None` while it unpacks.
    Updating(Option<u8>),
    /// Steam shows its sign-in window.
    SignIn,
    /// Signed in, and Steam is asked to close.
    Closing,
    /// Updated and signed in.
    Done,
    /// The watch ended without a sign-in: the first Play asks for it.
    Skipped,
}

impl FirstRun {
    /// The wire object: `{ phase, percent? }`.
    pub fn to_json(self) -> Value {
        let phase = match self {
            FirstRun::Installing => "installing",
            FirstRun::Starting => "starting",
            FirstRun::Updating(_) => "updating",
            FirstRun::SignIn => "signIn",
            FirstRun::Closing => "closing",
            FirstRun::Done => "done",
            FirstRun::Skipped => "skipped",
        };
        match self {
            FirstRun::Updating(Some(percent)) => json!({ "phase": phase, "percent": percent }),
            _ => json!({ "phase": phase }),
        }
    }
}

/// The percent in ` Downloading update (3,736 of 241,937 KB)...`. `None` for any other text or a zero total.
fn download_percent(text: &str) -> Option<u8> {
    let inner = text.split_once("Downloading update (")?.1;
    let (got, total) = inner.split_once(" KB)")?.0.split_once(" of ")?;
    let number = |s: &str| s.replace(',', "").parse::<u64>().ok();
    let (got, total) = (number(got)?, number(total)?);
    let percent = got.checked_mul(100)?.checked_div(total)?;
    u8::try_from(percent.min(100)).ok()
}

/// What Steam's two log tails show for a client started at `started_ms`: `None` once it is signed in, otherwise its state.
fn classify(
    bootstrap: &str,
    login: &str,
    started_ms: i64,
    zone: &dyn LocalZone,
) -> Option<FirstRun> {
    let cutoff = started_ms - CUTOFF_SLACK_MS;
    let logins = lines_at_or_after(login, cutoff, zone);
    let state = |line: &&str| latest_login_state(line).map(str::to_string);
    if logins.iter().filter_map(state).next_back().as_deref() == Some("Success") {
        return None;
    }
    // Once asked for, the sign-in is what the setup waits for, also while Steam checks what was typed.
    if logins
        .iter()
        .filter_map(state)
        .any(|word| word == "WaitingForCredentials")
    {
        return Some(FirstRun::SignIn);
    }
    for text in lines_at_or_after(bootstrap, cutoff, zone).iter().rev() {
        if text.contains("Downloading update (") {
            return Some(FirstRun::Updating(download_percent(text)));
        }
        if [
            "Download complete",
            "Extracting package",
            "Installing update",
            "Cleaning up",
            "Update complete",
        ]
        .iter()
        .any(|word| text.contains(word))
        {
            return Some(FirstRun::Updating(None));
        }
        if text.contains("Startup - ") {
            break;
        }
    }
    Some(FirstRun::Starting)
}

/// The wine launch of the bottled `steam.exe` with `args`. `Err` carries a fixed word.
fn spawn_steam(
    session: &SessionCtx,
    bottled: &BottledCtx,
    bottle_name: &str,
    args: &[&str],
) -> Result<(), String> {
    let steam_exe = facts::steam_exe_path(&bottled.user_home, bottle_name)
        .ok_or_else(|| "no-steam-exe".to_string())?;
    let composed = facts::settings(&*bottled.global, &*bottled.config, &*bottled.crossover);
    let settings = serde_json::from_value(composed.settings)
        .map_err(|_| "bottle-settings-unusable".to_string())?;
    let record_nothing: PidSink = Arc::new(|_pid| {});
    let mut command_parts = vec![steam_exe.to_string_lossy().into_owned()];
    command_parts.extend(args.iter().map(|arg| (*arg).to_string()));
    session
        .wine
        .spawn(WineLaunchSpec {
            app_id: SPAWN_ID.to_string(),
            generation: Generation::UNTRACKED,
            settings,
            command_parts,
            start_folder: String::new(),
            wait: false,
            proton_verb: "run",
            skip_prefix_check: true,
            wine_log: None,
            forward_shim_trace: false,
            pid_sink: record_nothing,
            crash_sink: Arc::new(|| {}),
            // The player signs in to this window, so it is not GameLib's to end (as the bottled Play's launcher).
            spawn_class: WineSpawnClass::Game,
        })
        .map(drop)
}

/// Starts the bottled Steam client for the first time and the one task that follows it. Never fails the setup: Steam is
/// installed by now, so a client that does not start is logged and left to the first Play ([`FirstRun::Skipped`]).
pub(super) fn start(session: &Arc<SessionCtx>, bottled: &Arc<BottledCtx>, bottle_name: &str) {
    let Some(tasks) = session.tasks() else {
        log::warn!("Steam bottled: first run: the session runtime is unavailable, not started");
        bottled.set_first_run(Some(FirstRun::Skipped));
        return;
    };
    let started_ms = super::launch::now_unix_ms();
    // No `-silent`: the sign-in window is what this run is for.
    if let Err(word) = spawn_steam(session, bottled, bottle_name, &[]) {
        log::warn!("Steam bottled: first run: Steam could not be started ({word})");
        bottled.set_first_run(Some(FirstRun::Skipped));
        return;
    }
    log::info!("Steam bottled: first run: Steam is started");
    bottled.set_first_run(Some(FirstRun::Starting));
    let registrant = session.shutdown.register(REGISTRANT_NAME);
    let token = session.shutdown.token();
    let (session, bottled) = (session.clone(), bottled.clone());
    let bottle_name = bottle_name.to_string();
    tasks.spawn(async move {
        let _registrant = registrant;
        let watched = watch(&session, &bottled, &bottle_name, started_ms, &token);
        let end = match token
            .run_until_cancelled(tokio::time::timeout(CAP, watched))
            .await
        {
            None => return,
            Some(Ok(end)) => end,
            Some(Err(_)) => {
                log::warn!("Steam bottled: first run: no sign-in within the cap, left to Play");
                FirstRun::Skipped
            }
        };
        log::info!("Steam bottled: first run: ended ({end:?})");
        bottled.set_first_run(Some(end));
    });
}

/// Whether Windows Steam runs. `None` when the listing could not be read, which proves nothing.
async fn steam_runs(session: &SessionCtx) -> Option<bool> {
    let listing = session.lister.list().await.ok()?;
    Some(facts::lists_steam_client(&listing))
}

/// Follows the client to its sign-in, or to its end without one.
async fn watch(
    session: &Arc<SessionCtx>,
    bottled: &Arc<BottledCtx>,
    bottle_name: &str,
    started_ms: i64,
    token: &CancellationToken,
) -> FirstRun {
    let dir = bottle_dir(&bottled.user_home, bottle_name);
    let mut last = FirstRun::Starting;
    let mut gone = 0;
    for poll in 1_u32.. {
        tokio::time::sleep(POLL).await;
        let state = read_state(dir.clone(), started_ms, bottled.zone.clone()).await;
        let Some(state) = state else {
            return close(session, bottled, bottle_name).await;
        };
        if state != last {
            bottled.set_first_run(Some(state));
            if state == FirstRun::SignIn {
                log::info!("Steam bottled: first run: Steam asks for a sign-in");
                raise_sign_in(session, bottled, token);
            }
            last = state;
        }
        if poll % LISTING_EVERY == 0 {
            match steam_runs(session).await {
                Some(true) => gone = 0,
                Some(false) => gone += 1,
                None => {}
            }
            if gone >= GONE_CHECKS {
                log::info!("Steam bottled: first run: Steam was closed before a sign-in");
                return FirstRun::Skipped;
            }
        }
    }
    FirstRun::Skipped
}

/// [`classify`] over the bottle's logs, read off the runtime's workers. A read that could not run is "nothing new".
async fn read_state(dir: PathBuf, started_ms: i64, zone: Arc<dyn LocalZone>) -> Option<FirstRun> {
    tokio::task::spawn_blocking(move || {
        let logs = log_paths(&dir);
        classify(
            &read_tail(&logs.bootstrap, MAX_TAIL_BYTES),
            &read_tail(&logs.login, MAX_TAIL_BYTES),
            started_ms,
            &*zone,
        )
    })
    .await
    .unwrap_or(Some(FirstRun::Starting))
}

/// Brings the sign-in window to the front once, and stops looking when the sign-in is over.
fn raise_sign_in(session: &SessionCtx, bottled: &Arc<BottledCtx>, token: &CancellationToken) {
    if token.is_cancelled() {
        return;
    }
    let state = bottled.first_run.clone();
    raise_loop(
        session,
        bottled,
        "setup-sign-in",
        SIGN_IN_SCRIPT,
        Late {
            script: SIGN_IN_SCRIPT,
            wanted: Box::new(move || super::read_first_run(&state) == Some(FirstRun::SignIn)),
        },
    );
}

/// Asks the signed-in client to close and waits for it, bounded. The setup is done either way.
async fn close(session: &Arc<SessionCtx>, bottled: &BottledCtx, bottle_name: &str) -> FirstRun {
    log::info!("Steam bottled: first run: signed in");
    bottled.set_first_run(Some(FirstRun::Closing));
    tokio::time::sleep(SETTLE).await;
    if super::launch::other_bottled_session_live(session, "") {
        log::info!("Steam bottled: first run: a bottled game is live, Steam is left running");
        return FirstRun::Done;
    }
    if let Err(word) = spawn_steam(session, bottled, bottle_name, &["-shutdown"]) {
        log::warn!("Steam bottled: first run: Steam could not be asked to close ({word})");
        return FirstRun::Done;
    }
    for _ in 0..CLOSE_POLLS {
        tokio::time::sleep(POLL).await;
        if steam_runs(session).await == Some(false) {
            log::info!("Steam bottled: first run: Steam closed");
            return FirstRun::Done;
        }
    }
    log::warn!("Steam bottled: first run: Steam still runs after it was asked to close");
    FirstRun::Done
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Mutex;

    use gamelib_core::process::BoxFuture;
    use gamelib_core::shutdown::Shutdown;

    use super::super::waiting::NoLocalZone;
    use super::*;
    use crate::session::ports::{ProcessLister, WineChild, WineLaunch};

    /// 2026-12-12 12:42:57 UTC.
    const STARTED: i64 = 1_797_079_377_000;
    const RUNNING: &str = "42 C:\\Program Files (x86)\\Steam\\steam.exe\n";

    fn state(bootstrap: &str, login: &str) -> Option<FirstRun> {
        classify(bootstrap, login, STARTED, &NoLocalZone)
    }

    /// The lines of a real first run (2026-12-30), stamps moved to this test's start.
    #[test]
    fn a_first_run_reads_as_its_own_log_tells_it() {
        let mut log = String::new();
        let mut then = |line: &str| {
            log.push_str(&format!("[2026-12-12 12:43:00] {line}\r\n"));
            state(&log, "")
        };
        assert_eq!(
            then("Startup - updater built May 20 2024 14:26:54"),
            Some(FirstRun::Starting)
        );
        assert_eq!(then("Downloading update..."), Some(FirstRun::Starting));
        assert_eq!(
            then("Downloading update (8,627 of 336,229 KB)..."),
            Some(FirstRun::Updating(Some(2)))
        );
        assert_eq!(
            then("Downloading update (336,229 of 336,229 KB)..."),
            Some(FirstRun::Updating(Some(100)))
        );
        for unpacking in [
            "Download complete.",
            "Extracting package...",
            "Installing update...",
        ] {
            assert_eq!(
                then(unpacking),
                Some(FirstRun::Updating(None)),
                "{unpacking}"
            );
        }
        assert_eq!(
            then("Update complete, launching Steam..."),
            Some(FirstRun::Updating(None))
        );
        // The second pass starts over.
        assert_eq!(
            then("Startup - updater built Jan 29 2026 14:35:32"),
            Some(FirstRun::Starting)
        );
        assert_eq!(
            then("Downloading update (129,333 of 256,733 KB)..."),
            Some(FirstRun::Updating(Some(50)))
        );
    }

    #[test]
    fn a_download_line_that_makes_no_sense_has_no_percent() {
        for text in [
            "Downloading update (1 of 0 KB)...",
            "Downloading update (x of 5 KB)...",
            "Downloading update (5 KB)...",
            "Downloading update...",
        ] {
            assert_eq!(download_percent(text), None, "{text}");
        }
        assert_eq!(
            download_percent("Downloading update (9 of 5 KB)..."),
            Some(100)
        );
    }

    #[test]
    fn the_sign_in_is_over_only_at_success_and_an_older_run_never_counts() {
        let asks = "[2026-12-12 12:44:08] [ None ] SetLoginState: WaitingForCredentials - OK\n";
        let checks = "[2026-12-12 12:44:23] [ x ] SetLoginState: WaitingForServerResponse - OK\n";
        let success = "[2026-12-12 12:44:37] [ x ] SetLoginState: Success - OK\n";
        assert_eq!(state("", asks), Some(FirstRun::SignIn));
        assert_eq!(
            state("", &format!("{asks}{checks}")),
            Some(FirstRun::SignIn)
        );
        assert_eq!(state("", checks), Some(FirstRun::Starting));
        assert_eq!(state("", &format!("{asks}{checks}{success}")), None);
        // A wrong password asks again.
        assert_eq!(
            state("", &format!("{success}{asks}")),
            Some(FirstRun::SignIn)
        );
        let old = "[2026-12-11 12:44:37] [ x ] SetLoginState: Success - OK\n";
        assert_eq!(state("", old), Some(FirstRun::Starting));
    }

    #[test]
    fn the_wire_object_carries_a_percent_only_while_downloading() {
        assert_eq!(
            FirstRun::Updating(Some(45)).to_json(),
            json!({ "phase": "updating", "percent": 45 })
        );
        assert_eq!(
            FirstRun::Updating(None).to_json(),
            json!({ "phase": "updating" })
        );
        assert_eq!(FirstRun::SignIn.to_json(), json!({ "phase": "signIn" }));
    }

    /// Steam as a rig: its spawns recorded, and running until it is asked to close or `gone` is set.
    #[derive(Default)]
    struct Steam {
        spawns: Mutex<Vec<Vec<String>>>,
        gone: Mutex<bool>,
        refuse: bool,
    }

    impl WineLaunch for Steam {
        fn spawn(&self, spec: WineLaunchSpec) -> Result<WineChild, String> {
            if self.refuse {
                return Err("spawn-refused".to_string());
            }
            if spec.command_parts.last().is_some_and(|a| a == "-shutdown") {
                *self.gone.lock().unwrap() = true;
            }
            self.spawns
                .lock()
                .unwrap()
                .push(spec.command_parts[1..].to_vec());
            Ok(WineChild {
                exit: Box::pin(std::future::pending()),
            })
        }
    }

    struct Lister(Arc<Steam>);

    impl ProcessLister for Lister {
        fn list(&self) -> BoxFuture<Result<String, &'static str>> {
            let gone = *self.0.gone.lock().unwrap();
            Box::pin(async move {
                Ok(if gone {
                    String::new()
                } else {
                    RUNNING.to_string()
                })
            })
        }
    }

    struct Rig {
        _home: tempfile::TempDir,
        login_log: PathBuf,
        session: Arc<SessionCtx>,
        bottled: Arc<BottledCtx>,
        steam: Arc<Steam>,
        shutdown: Shutdown,
    }

    fn rig(refuse: bool) -> Rig {
        let home = tempfile::tempdir().unwrap();
        let logs = log_paths(&bottle_dir(home.path(), "GameLibSteam"));
        fs::create_dir_all(logs.login.parent().unwrap()).unwrap();
        let shutdown = Shutdown::new();
        let steam = Arc::new(Steam {
            refuse,
            ..Steam::default()
        });
        let session = Arc::new(
            SessionCtx::new(shutdown.clone())
                .with_platform("linux")
                .with_wine(steam.clone())
                .with_lister(Arc::new(Lister(steam.clone())))
                .with_task_handle(tokio::runtime::Handle::current()),
        );
        struct Global;
        impl super::super::GlobalSettings for Global {
            fn settings(&self) -> Value {
                json!({ "wineVersion": { "bin": "/cx/wine", "name": "CrossOver", "type": "crossover" } })
            }
        }
        let bottled = Arc::new(
            BottledCtx::new(shutdown.clone(), home.path().to_path_buf())
                .with_global(Arc::new(Global)),
        );
        Rig {
            _home: home,
            login_log: logs.login,
            session,
            bottled,
            steam,
            shutdown,
        }
    }

    impl Rig {
        /// Lets the watch run until it publishes `want`, for at most `secs` of its own clock.
        async fn until(&self, want: FirstRun, secs: u64) {
            for _ in 0..secs * 10 {
                if self.bottled.first_run() == Some(want) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            panic!("still {:?}, wanted {want:?}", self.bottled.first_run());
        }

        fn login(&self, word: &str) {
            // A stamp far ahead is after any start, whatever the clock says.
            let line = format!("[2099-01-01 00:00:00] [ x ] SetLoginState: {word} - OK\n");
            fs::write(&self.login_log, line).unwrap();
        }

        fn spawns(&self) -> Vec<Vec<String>> {
            self.steam.spawns.lock().unwrap().clone()
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_signed_in_steam_is_asked_to_close_and_the_setup_is_done() {
        let rig = rig(false);
        start(&rig.session, &rig.bottled, "GameLibSteam");
        assert_eq!(rig.bottled.first_run(), Some(FirstRun::Starting));
        assert_eq!(rig.spawns(), [Vec::<String>::new()]);
        rig.login("WaitingForCredentials");
        rig.until(FirstRun::SignIn, 10).await;
        rig.login("Success");
        rig.until(FirstRun::Done, 60).await;
        assert_eq!(rig.spawns(), [vec![], vec!["-shutdown".to_string()]]);
        assert!(rig.shutdown.held().is_empty(), "the registrant is dropped");
    }

    #[tokio::test(start_paused = true)]
    async fn a_steam_the_player_closes_ends_as_skipped_but_a_restart_does_not() {
        let rig = rig(false);
        start(&rig.session, &rig.bottled, "GameLibSteam");
        // Steam is away for a moment at its own restart.
        *rig.steam.gone.lock().unwrap() = true;
        tokio::time::sleep(Duration::from_secs(8)).await;
        *rig.steam.gone.lock().unwrap() = false;
        tokio::time::sleep(Duration::from_secs(60)).await;
        assert_eq!(rig.bottled.first_run(), Some(FirstRun::Starting));
        *rig.steam.gone.lock().unwrap() = true;
        rig.until(FirstRun::Skipped, 40).await;
        assert_eq!(rig.spawns().len(), 1, "nothing is asked to close");
    }

    #[tokio::test(start_paused = true)]
    async fn a_sign_in_nobody_answers_ends_at_the_cap() {
        let rig = rig(false);
        start(&rig.session, &rig.bottled, "GameLibSteam");
        rig.login("WaitingForCredentials");
        rig.until(FirstRun::SignIn, 10).await;
        tokio::time::sleep(CAP).await;
        assert_eq!(rig.bottled.first_run(), Some(FirstRun::Skipped));
        assert_eq!(rig.spawns().len(), 1, "Steam is left to the player");
    }

    #[tokio::test(start_paused = true)]
    async fn a_quit_ends_the_watch_and_a_refused_start_skips_it() {
        let watched = rig(false);
        start(&watched.session, &watched.bottled, "GameLibSteam");
        assert_eq!(watched.shutdown.held(), [REGISTRANT_NAME]);
        watched.shutdown.token().cancel();
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert!(watched.shutdown.held().is_empty());
        assert_eq!(watched.spawns().len(), 1);

        let refused = rig(true);
        start(&refused.session, &refused.bottled, "GameLibSteam");
        assert_eq!(refused.bottled.first_run(), Some(FirstRun::Skipped));
    }
}
