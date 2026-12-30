//! The Wine window raiser (88.3-13, 82 row `window-raiser`, D-21): bring a Wine or CrossOver game's window to the
//! front on macOS. The game window is a separate unbundled Wine process that macOS focus-stealing protection
//! leaves behind GameLib, so Play looks dead.
//!
//! The port of `createWineWindowRaiser` in `utils/wineWindowRaise.ts`. Mechanism: `osascript` and System Events
//! `set frontmost`, run as a Helper through `ctx.engine.proc` (never a bare spawn). It targets the matched pids
//! first, then falls back to the Windows exe's process name (a matched pid may be a helper that does not own the
//! window). Best-effort: it never fails, is a no-op off macOS and for empty input, and is bounded: at most
//! [`MAX_ATTEMPTS`] attempts [`ATTEMPT_SPACING`] apart, stopping at the first raise, then one [`SETTLE`] re-raise.
//!
//! The AppleScript text is [`RAISE_SCRIPT`], a constant. A pid or a name travels only as an argv element after the
//! count of pids, so a hostile exe name cannot alter the script (T-88.3-29); a pid that is not all ASCII digits is
//! dropped before it is passed.
//!
//! The TS raiser's `stop()` has no twin: it cancelled the pending timer and left the call pending forever (a D-20
//! candidate, `2026-11-28-wine-window-raise-stop-never-settles`). Here the wait between attempts ends on the
//! shutdown token and the call returns, and a run holds a shutdown `Registrant` only while it is in flight. Nothing
//! is logged for a stop. The `osascript` run itself has no time limit, as in the TS (a first run waits on the
//! Automation consent prompt); the shutdown token ends it, so a raise is bounded at about 21 s unless a prompt is held. Every wait is `tokio::time`, so a replay runs on a paused clock.
//!
//! Log lines go to the general log under the `Steam` prefix with the TS text, `raiseWineGameWindow [<context>]: ...`.
//! A failed spawn is one warning line with the fixed text `osascript raise failed`; the OS's own error text is not
//! logged (`golden/window_raise/deltas.json`, `spawn-failure-text`).
//!
//! **The install raise** ([`start_install_raise`], debug `gamelib-window-stays-in-front`): an Epic, GOG or Amazon
//! launch on macOS never called the raiser, so the game's window opened behind GameLib, which stays the active app
//! (macOS keeps an unbundled Wine process from activating past it). The install raise is the runner launches' twin of
//! the bottle monitor's raise. It finds the game's processes the way the non-Steam first-match watch does (spike 068,
//! `z-path`): a process whose command line is under the game's install folder (the unix, `Z:` and `Y:` forms) and names
//! a Windows `.exe`. It matches the folder, not the exe the runner declares, because that exe can be a stub (Caravan
//! SandWitch's `fuel.json` names `CaravanSandWitch.exe`; the window belongs to its `-Win64-Shipping.exe` child), and
//! it lists the processes again on every attempt so a child that starts later is found. It waits for the first such
//! process (up to the watch's own cap), then makes the same bounded attempts as [`raise_wine_window`], stopping at the
//! first raise plus one settle re-raise. Its lines go to the general log under the `Backend` prefix. A sideload launch uses
//! it too, with the folder of its executable as the install folder (quick 261224-854).

use std::time::Duration;

use gamelib_core::process::{ProcSpec, SpecOutput, SpecRunner};
use gamelib_engine::ctx::Platform;
use gamelib_engine::launch::process_listing::{list_processes_via, parse_ps_line};
use gamelib_engine::launch::watch::{
    derive_game_process_prefixes, matches as command_matches, DEFAULT_MAX_DURATION_MS,
    MAX_CONSECUTIVE_LISTING_FAILURES, POLL_MS,
};
use gamelib_log::format::is_js_space;
use gamelib_log::{Level, Prefix};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

use crate::ctx::LaunchCtx;

/// The most attempts one raise makes.
pub const MAX_ATTEMPTS: u32 = 12;
/// The wait between two attempts.
pub const ATTEMPT_SPACING: Duration = Duration::from_millis(1500);
/// The wait between the first hit and the one re-raise (the window may have been recreated).
pub const SETTLE: Duration = Duration::from_millis(2500);
/// The label of the run in the spawn seam's child registry.
pub const RAISE_LABEL: &str = "window-raise";

/// The AppleScript, byte for byte the TS `RAISE_SCRIPT`. Arguments: the count of pids, the pids, then the names.
pub const RAISE_SCRIPT: &str = "on run argv
  set theArgs to argv
  set pidCount to (item 1 of theArgs) as integer
  set argCount to count of theArgs
  tell application \"System Events\"
    repeat with i from 1 to pidCount
      set pidVal to (item (i + 1) of theArgs) as integer
      set procs to (every process whose unix id is pidVal and visible is true)
      if (count of procs) > 0 then
        set p to item 1 of procs
        set frontmost of p to true
        return (name of p) & \" pid=\" & (unix id of p)
      end if
    end repeat
    repeat with j from (pidCount + 2) to argCount
      set nameVal to (item j of theArgs)
      set procs to (every process whose name is nameVal and visible is true)
      if (count of procs) > 0 then
        set p to item 1 of procs
        set frontmost of p to true
        return (name of p) & \" pid=\" & (unix id of p)
      end if
    end repeat
    return \"none\"
  end tell
end run";

/// One raise (`launch_window_raise`'s argument). Strict: an unknown key is a bad argument.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RaiseArgs {
    /// Names the caller in the log lines (`bridge:<appName>`, ...).
    pub context: String,
    /// The pids to raise, as the text of the process table. A value that is not all ASCII digits is dropped.
    #[serde(default)]
    pub pids: Option<Vec<String>>,
    /// The process names to try when no pid has a window. An empty name is dropped.
    #[serde(default)]
    pub process_names: Option<Vec<String>>,
}

/// `C:\Games\X\X.exe -arg` -> `X.exe`; `D:/Games/X.exe` -> `X.exe`; `None` when no `.exe` ends the program path.
///
/// The program path ends at the first `.exe` followed by a space or the end of the text (`run.exe other.exe` ->
/// `run.exe`, `b.exe.bak` -> `None`), and the name follows the last backslash or forward slash before it. It is the
/// twin of the TS `windowsExeNameFromCommand`, and both answer the same (quick 261128-r55,
/// `golden/window_raise/deltas.json`, `exe-name-cut-at-the-program-exe-on-either-separator`).
pub fn windows_exe_name_from_command(command: &str) -> Option<String> {
    let bytes = command.as_bytes();
    let at = (0..bytes.len().saturating_sub(3)).find(|&i| {
        bytes[i..i + 4].eq_ignore_ascii_case(b".exe")
            && matches!(bytes.get(i + 4), None | Some(b' '))
    })?;
    // `.exe` is ASCII, so `at + 4` is a character boundary.
    let up_to_exe = &command[..at + 4];
    // Both separators are one-byte ASCII, so `sep + 1` is a character boundary.
    let name = match up_to_exe.rfind(['\\', '/']) {
        Some(sep) => &up_to_exe[sep + 1..],
        None => up_to_exe,
    };
    (!name.is_empty()).then(|| name.to_string())
}

/// The pids that survive the filter: non-empty and all ASCII digits (the TS `/^\d+$/`; JS `\d` is ASCII only).
pub fn clean_pids(pids: Option<&[String]>) -> Vec<String> {
    pids.unwrap_or_default()
        .iter()
        .filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        .cloned()
        .collect()
}

/// The pids and names a raise can use, or `None` when neither is left.
fn usable_targets(pids: &[String], names: &[String]) -> Option<GameTargets> {
    let targets = GameTargets {
        pids: clean_pids(Some(pids)),
        names: names.iter().filter(|n| !n.is_empty()).cloned().collect(),
    };
    (!targets.pids.is_empty() || !targets.names.is_empty()).then_some(targets)
}

/// What one `osascript` attempt came to.
enum Attempt {
    /// The matched process, `<name> pid=<pid>`.
    Hit(String),
    Miss,
    /// The shutdown token ended the run.
    Cancelled,
}

/// Waits `period`, or answers `false` when `token` fires first.
async fn wait(token: &CancellationToken, period: Duration) -> bool {
    tokio::select! {
        biased;
        _ = token.cancelled() => false,
        _ = tokio::time::sleep(period) => true,
    }
}

fn log_warning(ctx: &LaunchCtx, log: Prefix, text: &str) {
    ctx.log_sink.general(log, Level::Warning, text);
}

/// The `osascript` argv of one attempt: the script, the count of pids, the pids, then the names.
fn raise_argv(pids: &[String], names: &[String]) -> Vec<String> {
    let mut argv = vec![
        "-e".to_string(),
        RAISE_SCRIPT.to_string(),
        pids.len().to_string(),
    ];
    argv.extend(pids.iter().cloned());
    argv.extend(names.iter().cloned());
    argv
}

async fn try_raise(
    ctx: &LaunchCtx,
    argv: &[String],
    prefix: &str,
    log: Prefix,
    token: &CancellationToken,
) -> Attempt {
    let mut spec = ProcSpec::new(RAISE_LABEL, "osascript");
    spec.argv = argv.to_vec();
    // No time limit, as the TS had none: a first run may wait on the Automation consent prompt, and killing it would
    // only raise the prompt again. The shutdown token ends it.
    spec.cancel = Some(token.clone());
    let out: SpecOutput = ctx.engine.proc.run(spec, None).await;
    if out.cancelled {
        return Attempt::Cancelled;
    }
    // The spawn seam answers no code, no signal and no flag when the program could not be started.
    let failed = out.code.is_none() && out.signal.is_none() && !out.timed_out;
    if failed {
        log_warning(ctx, log, &format!("{prefix} osascript raise failed"));
        return Attempt::Miss;
    }
    let line = out.stdout.trim_matches(is_js_space);
    if line.is_empty() || line == "none" {
        Attempt::Miss
    } else {
        Attempt::Hit(line.to_string())
    }
}

/// `createWineWindowRaiser().raise`: the whole raise, answering when it is over (a hit and its settle re-raise,
/// twelve misses, a no-op or the shutdown). Never an error.
pub async fn raise_wine_window(ctx: &LaunchCtx, args: RaiseArgs) {
    raise_wine_window_with(ctx, args, || {}).await;
}

/// [`raise_wine_window`], telling the caller at the first hit. `on_raised` runs once, after the `raised` line and before
/// the settle wait, and never when no window was raised (twelve misses, a no-op or a shutdown before a hit). The settle
/// re-raise does not call it.
pub async fn raise_wine_window_with(
    ctx: &LaunchCtx,
    args: RaiseArgs,
    on_raised: impl FnOnce() + Send,
) {
    raise_wine_window_following(ctx, args, || None, on_raised).await;
}

/// [`raise_wine_window_with`] for a game whose processes change while the raise runs. `latest` is asked before every
/// attempt but the first, and before the settle re-raise, for the pids and names to try from then on; the last set stands
/// when it answers `None` or a set with nothing usable. An Unreal game's `<Game>.exe` is a stub with no window, and the
/// child that owns the window starts after it was matched (quick 261230-i41, Ranch Simulator).
pub async fn raise_wine_window_following(
    ctx: &LaunchCtx,
    args: RaiseArgs,
    latest: impl Fn() -> Option<GameTargets> + Send,
    on_raised: impl FnOnce() + Send,
) {
    if ctx.engine.platform != Platform::Mac {
        return;
    }
    let Some(mut targets) = usable_targets(
        args.pids.as_deref().unwrap_or_default(),
        args.process_names.as_deref().unwrap_or_default(),
    ) else {
        return;
    };
    let refresh = |targets: &mut GameTargets| {
        if let Some(fresh) = latest().and_then(|t| usable_targets(&t.pids, &t.names)) {
            *targets = fresh;
        }
    };

    // Held only while the raise is in flight: the exit path waits for a running attempt (or cancels it).
    let _registrant = ctx.engine.shutdown.register(RAISE_LABEL);
    let token = ctx.engine.shutdown.token();

    let prefix = format!("raiseWineGameWindow [{}]:", args.context);

    let mut raised: Option<String> = None;
    for attempt in 0..MAX_ATTEMPTS {
        if token.is_cancelled() {
            return;
        }
        if attempt > 0 {
            if !wait(&token, ATTEMPT_SPACING).await {
                return;
            }
            refresh(&mut targets);
        }
        let argv = raise_argv(&targets.pids, &targets.names);
        match try_raise(ctx, &argv, &prefix, Prefix::Steam, &token).await {
            Attempt::Hit(found) => {
                raised = Some(found);
                break;
            }
            Attempt::Miss => {}
            Attempt::Cancelled => return,
        }
    }

    match raised {
        Some(found) => {
            ctx.log_sink.general(
                Prefix::Steam,
                Level::Info,
                &format!("{prefix} raised ({found})"),
            );
            on_raised();
            if !wait(&token, SETTLE).await {
                return;
            }
            refresh(&mut targets);
            let argv = raise_argv(&targets.pids, &targets.names);
            // The re-raise's own answer is not read; a failure is its warning line.
            let _ = try_raise(ctx, &argv, &prefix, Prefix::Steam, &token).await;
        }
        None => log_warning(
            ctx,
            Prefix::Steam,
            &format!(
                "{prefix} no matching process after {MAX_ATTEMPTS} attempts (pids={} names={})",
                targets.pids.join(","),
                targets.names.join(",")
            ),
        ),
    }
}

/// The most pids one install raise hands to `osascript` (a game's own processes are a handful; this bounds the argv
/// and the work of the script, which asks System Events about each pid in turn).
pub const MAX_INSTALL_PIDS: usize = 16;

/// What one install raise is told.
#[derive(Debug, Clone)]
pub struct InstallRaiseArgs {
    /// Names the caller in the log lines (`<runner>:<appName>`).
    pub context: String,
    /// The game's install folder, as the runner records it (a sideload: the folder of its executable). A path that is not absolute starts nothing.
    pub install_path: String,
}

/// A game's Windows processes in one `ps` listing: the pids, then the exe names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameTargets {
    pub pids: Vec<String>,
    pub names: Vec<String>,
}

impl GameTargets {
    fn is_empty(&self) -> bool {
        self.pids.is_empty()
    }
}

/// The processes of a `ps -axo pid=,command=` listing whose command line is under one of the install `prefixes`
/// (lowercased, from [`derive_game_process_prefixes`]) **and** names a Windows `.exe`, in listing order, at most
/// [`MAX_INSTALL_PIDS`]. The `.exe` requirement keeps an editor, a Finder helper or `open` that merely has a file of the
/// install folder on its command line from being raised. A pid is all ASCII digits by the listing's own parse.
pub fn game_targets(listing: &str, prefixes: &[String]) -> GameTargets {
    let mut targets = GameTargets::default();
    for line in listing.split('\n') {
        let Some((pid, command)) = parse_ps_line(line) else {
            continue;
        };
        if !command_matches(&command.to_lowercase(), prefixes) {
            continue;
        }
        let Some(name) = windows_exe_name_from_command(&command) else {
            continue;
        };
        if targets.pids.len() >= MAX_INSTALL_PIDS {
            break;
        }
        targets.pids.push(pid);
        if !targets.names.contains(&name) {
            targets.names.push(name);
        }
    }
    targets
}

/// What one listing came to.
enum Snapshot {
    /// The shutdown token ended the run.
    Cancelled,
    /// The listing could not be made (`ps` and `pgrep` both failed).
    Failed,
    Seen(GameTargets),
}

async fn snapshot(
    proc: &dyn SpecRunner,
    prefixes: &[String],
    token: &CancellationToken,
) -> Snapshot {
    tokio::select! {
        biased;
        () = token.cancelled() => Snapshot::Cancelled,
        listing = list_processes_via(proc) => match listing {
            Ok(text) => Snapshot::Seen(game_targets(&text, prefixes)),
            Err(_) => Snapshot::Failed,
        },
    }
}

/// The bottle or prefix folder an install path is inside of (what precedes its first `/drive_c/`), if any. A process that
/// runs from there has a `C:` command line.
fn bottle_dir_of(install_path: &str) -> Option<&str> {
    install_path.find("/drive_c/").map(|at| &install_path[..at])
}

/// The lowercased command-line forms of `install_path`, or `None` off macOS or for a path with no usable form.
fn install_prefixes(ctx: &LaunchCtx, install_path: &str) -> Option<Vec<String>> {
    if ctx.engine.platform != Platform::Mac {
        return None;
    }
    let home = ctx.engine.paths.user_home.to_string_lossy();
    let prefixes = derive_game_process_prefixes(install_path, &home, bottle_dir_of(install_path));
    (!prefixes.is_empty()).then_some(prefixes)
}

/// Waits for the first process under the install folder: lists every [`POLL_MS`] until one shows, the watch's own cap
/// passes ([`DEFAULT_MAX_DURATION_MS`]), twenty listings in a row fail, or the shutdown token fires.
async fn wait_for_game(
    ctx: &LaunchCtx,
    prefixes: &[String],
    prefix: &str,
    token: &CancellationToken,
) -> Option<GameTargets> {
    let proc: &dyn SpecRunner = &*ctx.engine.proc;
    let cap = tokio::time::sleep(Duration::from_millis(DEFAULT_MAX_DURATION_MS));
    tokio::pin!(cap);
    let mut failures: u32 = 0;
    loop {
        let seen = tokio::select! {
            biased;
            () = &mut cap => {
                ctx.log_sink.general(
                    Prefix::Backend,
                    Level::Info,
                    &format!("{prefix} no game process seen under the install folder, gave up"),
                );
                return None;
            }
            seen = snapshot(proc, prefixes, token) => seen,
        };
        match seen {
            Snapshot::Cancelled => return None,
            Snapshot::Seen(targets) if !targets.is_empty() => return Some(targets),
            Snapshot::Seen(_) => failures = 0,
            Snapshot::Failed => {
                failures += 1;
                if failures >= MAX_CONSECUTIVE_LISTING_FAILURES {
                    log_warning(
                        ctx,
                        Prefix::Backend,
                        &format!("{prefix} the process listing failed {failures} times, gave up"),
                    );
                    return None;
                }
            }
        }
        tokio::select! {
            biased;
            () = token.cancelled() => return None,
            () = &mut cap => {
                ctx.log_sink.general(
                    Prefix::Backend,
                    Level::Info,
                    &format!("{prefix} no game process seen under the install folder, gave up"),
                );
                return None;
            }
            () = tokio::time::sleep(Duration::from_millis(POLL_MS)) => {}
        }
    }
}

/// The body of an install raise, after the checks and the registrant: wait for the game's process, then up to
/// [`MAX_ATTEMPTS`] attempts [`ATTEMPT_SPACING`] apart, each over a fresh listing, stopping at the first raise, then
/// one [`SETTLE`] re-raise over a fresh listing. Never an error.
async fn install_raise_body(
    ctx: &LaunchCtx,
    context: &str,
    prefixes: &[String],
    token: &CancellationToken,
) {
    let prefix = format!("raiseWineGameWindow [{context}]:");
    let proc: &dyn SpecRunner = &*ctx.engine.proc;
    let Some(mut targets) = wait_for_game(ctx, prefixes, &prefix, token).await else {
        return;
    };

    let mut raised: Option<String> = None;
    for attempt in 0..MAX_ATTEMPTS {
        if attempt > 0 {
            if !wait(token, ATTEMPT_SPACING).await {
                return;
            }
            match snapshot(proc, prefixes, token).await {
                Snapshot::Cancelled => return,
                Snapshot::Seen(fresh) => targets = fresh,
                // Keep the last set: a listing that failed says nothing about the game.
                Snapshot::Failed => {}
            }
        }
        if targets.is_empty() {
            continue;
        }
        let argv = raise_argv(&targets.pids, &targets.names);
        match try_raise(ctx, &argv, &prefix, Prefix::Backend, token).await {
            Attempt::Hit(found) => {
                raised = Some(found);
                break;
            }
            Attempt::Miss => {}
            Attempt::Cancelled => return,
        }
    }

    match raised {
        Some(found) => {
            ctx.log_sink.general(
                Prefix::Backend,
                Level::Info,
                &format!("{prefix} raised ({found})"),
            );
            if !wait(token, SETTLE).await {
                return;
            }
            // The window may have been recreated (a launcher or settings window replaced by the game's): raise
            // whatever the game owns now. A game that has gone has nothing to raise.
            match snapshot(proc, prefixes, token).await {
                Snapshot::Cancelled => {}
                Snapshot::Seen(fresh) if fresh.is_empty() => {}
                Snapshot::Seen(fresh) => {
                    let argv = raise_argv(&fresh.pids, &fresh.names);
                    let _ = try_raise(ctx, &argv, &prefix, Prefix::Backend, token).await;
                }
                Snapshot::Failed => {
                    let argv = raise_argv(&targets.pids, &targets.names);
                    let _ = try_raise(ctx, &argv, &prefix, Prefix::Backend, token).await;
                }
            }
        }
        None => log_warning(
            ctx,
            Prefix::Backend,
            &format!(
                "{prefix} no window to raise after {MAX_ATTEMPTS} attempts (pids={} names={})",
                targets.pids.join(","),
                targets.names.join(",")
            ),
        ),
    }
}

/// The install raise, run to its end in the caller's task: the whole raise, answering when it is over (a hit and its
/// settle re-raise, twelve misses, a game that never showed, a no-op or the shutdown). Holds a shutdown registrant
/// while it is in flight. A no-op off macOS and for an install path with no usable form. Never an error.
pub async fn raise_game_window_for_install(ctx: &LaunchCtx, args: InstallRaiseArgs) {
    let Some(prefixes) = install_prefixes(ctx, &args.install_path) else {
        return;
    };
    let _registrant = ctx.engine.shutdown.register(RAISE_LABEL);
    let token = ctx.engine.shutdown.token();
    install_raise_body(ctx, &args.context, &prefixes, &token).await;
}

/// Starts the install raise as a task of its own and answers at once: `true` when one is running. A no-op (`false`)
/// off macOS, for an install path with no usable form and outside a tokio runtime. The task holds a shutdown
/// registrant from before it is spawned until it ends, and ends on the shutdown token; every wait is bounded (the
/// process wait by the watch's own cap, the attempts by [`MAX_ATTEMPTS`]). A second raise for the same game (a launch
/// that never showed, played again) runs beside the first; both stop at their first raise.
pub fn start_install_raise(ctx: &LaunchCtx, args: InstallRaiseArgs) -> bool {
    let Some(prefixes) = install_prefixes(ctx, &args.install_path) else {
        return false;
    };
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return false;
    };
    let registrant = ctx.engine.shutdown.register(RAISE_LABEL);
    let token = ctx.engine.shutdown.token();
    let ctx = ctx.clone();
    runtime.spawn(async move {
        let _registrant = registrant;
        install_raise_body(&ctx, &args.context, &prefixes, &token).await;
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe_names_are_cut_at_the_exe_that_ends_the_program_path() {
        let name = |s: &str| windows_exe_name_from_command(s);
        assert_eq!(
            name("C:\\Games\\Avernum 6\\Avernum 6.exe -x").as_deref(),
            Some("Avernum 6.exe")
        );
        assert_eq!(name("game.EXE").as_deref(), Some("game.EXE"));
        assert_eq!(name("/usr/bin/foo"), None);
        assert_eq!(name(""), None);
        assert_eq!(name(".ex"), None);
        assert_eq!(name(".exe").as_deref(), Some(".exe"));
        // A multi-byte character before the extension does not split a character.
        assert_eq!(name("C:\\é\\é.exe").as_deref(), Some("é.exe"));
        // Either separator, and the `.exe` that ends the program path (quick 261128-r55).
        assert_eq!(
            name("D:/Games/Forward/Slash.exe").as_deref(),
            Some("Slash.exe")
        );
        assert_eq!(name("C:\\a\\b.exe.bak"), None);
        assert_eq!(name("run.exe other.exe").as_deref(), Some("run.exe"));
        // The same six parity vectors as `raise.shims.test.ts`.
        assert_eq!(
            name("/Volumes/Games/Fallout 2/fallout2.exe -windowed").as_deref(),
            Some("fallout2.exe")
        );
        assert_eq!(
            name("C:\\Games\\Mixed/bin\\x64/game.exe -dx11").as_deref(),
            Some("game.exe")
        );
        assert_eq!(name("C:\\a\\b.exe.bak\\c.exe -x").as_deref(), Some("c.exe"));
        assert_eq!(name("game.exes"), None);
        assert_eq!(
            name("C:\\\u{130}\\\u{130}.exe -x").as_deref(),
            Some("\u{130}.exe")
        );
        assert_eq!(
            name("C:\\\u{e9}\\\u{e9}.exe").as_deref(),
            Some("\u{e9}.exe")
        );
    }

    #[test]
    fn a_pid_is_kept_only_when_it_is_all_ascii_digits() {
        let pids = ["12", "x", "7; rm", "034", "", "١٢", "5\n"].map(String::from);
        assert_eq!(clean_pids(Some(&pids)), vec!["12", "034"]);
        assert!(clean_pids(None).is_empty());
    }

    #[test]
    fn the_arguments_are_strict_and_camel_case() {
        let ok: RaiseArgs = serde_json::from_value(serde_json::json!({
            "context": "c", "pids": ["1"], "processNames": ["a.exe"]
        }))
        .unwrap();
        assert_eq!(
            ok.process_names.as_deref(),
            Some(&["a.exe".to_string()][..])
        );
        let bare: RaiseArgs =
            serde_json::from_value(serde_json::json!({ "context": "c" })).unwrap();
        assert!(bare.pids.is_none() && bare.process_names.is_none());
        assert!(serde_json::from_value::<RaiseArgs>(serde_json::json!({
            "context": "c", "script": "x"
        }))
        .is_err());
        assert!(serde_json::from_value::<RaiseArgs>(serde_json::json!({ "pids": [] })).is_err());
    }

    #[test]
    fn the_script_is_constant_text_with_no_placeholder_for_an_argument() {
        // Everything an argument could be spliced into would need a marker in the text.
        assert!(!RAISE_SCRIPT.contains("{}") && !RAISE_SCRIPT.contains("%s"));
        assert!(RAISE_SCRIPT.starts_with("on run argv\n") && RAISE_SCRIPT.ends_with("end run"));
    }

    #[test]
    fn game_targets_are_the_exe_processes_under_the_install_folder() {
        let prefixes =
            derive_game_process_prefixes("/Users/u/Games/Caravan SandWitch", "/Users/u", None);
        let listing = [
            // The Wine wrapper line: under the folder, but its `.exe` is quoted, so no name and not a target.
            "100 wine \"/Users/u/Games/Caravan SandWitch/CaravanSandWitch.exe\"",
            // The stub and its child, in the `Y:` and `Z:` forms.
            "101 Y:\\Games\\Caravan SandWitch\\CaravanSandWitch.exe",
            "202 Z:\\Users\\u\\Games\\Caravan SandWitch\\CaravanSandWitch\\Binaries\\Win64\\CaravanSandWitch-Win64-Shipping.exe -log",
            // Another folder, a longer folder name and an editor on a file of the install folder.
            "303 Z:\\Users\\u\\Games\\Other\\Other.exe",
            "304 Z:\\Users\\u\\Games\\Caravan SandWitch Remaster\\R.exe",
            "305 /Applications/Editor.app/Contents/MacOS/Editor /Users/u/Games/Caravan SandWitch/notes.txt",
            // Not a ps line.
            "garbage",
        ]
        .join("\n");
        assert_eq!(
            game_targets(&listing, &prefixes),
            GameTargets {
                pids: vec!["101".into(), "202".into()],
                names: vec![
                    "CaravanSandWitch.exe".into(),
                    "CaravanSandWitch-Win64-Shipping.exe".into()
                ],
            }
        );
        assert!(game_targets("", &prefixes).is_empty());
    }

    #[test]
    fn a_game_inside_a_bottle_is_matched_by_its_c_drive_form() {
        let install = "/Users/u/Bottles/Steam/drive_c/Games/Foo";
        assert_eq!(bottle_dir_of(install), Some("/Users/u/Bottles/Steam"));
        assert_eq!(bottle_dir_of("/Users/u/Games/Foo"), None);
        // The drive's own root is not a game folder: no `C:` form that would match every program of the bottle.
        assert_eq!(bottle_dir_of("/Users/u/Bottles/Steam/drive_c"), None);
        let prefixes = derive_game_process_prefixes(install, "/Users/u", bottle_dir_of(install));
        let listing = "7 C:\\Games\\Foo\\Binaries\\Foo-Win64-Shipping.exe\n8 C:\\windows\\system32\\services.exe";
        assert_eq!(game_targets(listing, &prefixes).pids, vec!["7"]);
    }

    #[test]
    fn game_targets_are_capped_and_names_are_not_repeated() {
        let prefixes = derive_game_process_prefixes("/g/x", "/h", None);
        let listing: String = (1..=40)
            .map(|pid| format!("{pid} Z:\\g\\x\\Game.exe\n"))
            .collect();
        let targets = game_targets(&listing, &prefixes);
        assert_eq!(targets.pids.len(), MAX_INSTALL_PIDS);
        assert_eq!(targets.names, vec!["Game.exe".to_string()]);
    }
}
