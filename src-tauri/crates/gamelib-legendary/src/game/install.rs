//! `LegendaryGame.install`, `installEA` and `installUbisoft` (games.ts 582-796) up to their result.
//!
//! The install of an Epic title runs `legendary install` under the app name's abort id, observed (so the progress
//! parser sees every chunk and the run is never joined to an identical one, Pitfall 14), with the per-game `install`
//! log writer. A run that printed `MemoryError:` on stderr, whatever its exit, is run once more with
//! `--max-shared-memory 5000` and the same log message prefix. The result is `abort` for an aborted run, `error` (logged unless the text names a
//! signal) for a failed one, and `done` otherwise; a `done` install logs `Finished installing <app>` first.
//!
//! legendary's exit code decides nothing on its own (quick 261228-8i2): it records the game in `installed.json` and exits 0
//! also when its file writer gave up. So every run is watched as it prints. A run that failed, by its result or by a line
//! legendary prints for a failure, answers `error` (with the cause `diskFull` when a line says so) after
//! [`InstalledBefore::put_back`] has taken legendary's record back; the downloaded files stay. A run that ended well by
//! its exit and printed neither a failure nor a success line is kept and answered `done` with `unconfirmed`. The record
//! is put back before the `MemoryError:` retry as well, and no retry is started when that cannot be done.
//!
//! Cancel, pause and quit leave the record as legendary left it: an abort is read before the verdict and puts nothing
//! back, and a quit drops the op, also in the short time between the child's end and the put-back.
//!
//! What the TS did after a `done`: the desktop shortcuts stay in the TS caller (`golden/flows/deltas.json`,
//! `install-post-steps-run-in-ts`, they act on the TS-owned shortcut service). On a Mac host, a native Mac install
//! then refreshes the installed list and checks the one title's arch here, under the op's await
//! ([`library::check_installed_mac_arch`], 91.2-24, D-48 batch B).
//!
//! EA and Ubisoft titles remove whatever installer their launcher has in `<toolsPath>/redist/legendary` and download it
//! fresh over its fixed HTTPS URL, every time. On Windows it runs only when its Authenticode signature verifies and its
//! signer is one of the launcher's (`signature.rs`), and the title is recorded in `third-party-installed.json` when the
//! installer exited 0 (exit code 3 is an abort; any other code, or an installer a signal or a timeout ended, answers an
//! error naming the code and records nothing). On macOS and Linux no installer runs here (the launch's setup step runs
//! the downloaded installer in the prefix, `launch/setup.rs`) and the title is recorded as before.
//!
//! Fixed under D-15 (a delta in `golden/flows/deltas.json` each): an install or update of an app whose install or update is
//! in flight is refused with `legendary_install:already-running` / `legendary_update:already-running`, the abort id
//! claimed under the runner's abort-table lock for the whole op, the retry run included
//! (`legendary-install-refuses-an-app-in-flight`, D-48 B); the EA and Ubisoft installer's exit code is read before the
//! title is recorded (`legendary-third-party-install-reads-the-exit-code`), and that installer is removed, downloaded
//! again and checked for its signer before it runs (`legendary-third-party-installer-is-checked-before-it-runs`, D-54);
//! the MemoryError retry reads what the failed run
//! printed on stderr, not the result's `stderr`, which the runner replaces with the exit text when the exit is not zero
//! (`legendary-install-memory-error-retry-reads-the-run-output`); it runs once per install; and the retry's run carries
//! the first run's `Installing <app>` log message prefix, which the TS gave it none (`legendary-install-retry-carries-the-prefix`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use gamelib_core::helper_output::{FailCause, Helper};
use gamelib_core::process::Pipe;
use gamelib_launch::runner::call_runner::{claim_abort_id, RunnerHost};
use gamelib_launch::runner::stream::OutputSink;
use gamelib_launch::runner::watched::WatchedSink;
use gamelib_log::{Level, Prefix};

use super::{
    game_view, log_writer, manifest_download_size, run_settings, GameView, RunSettings, Status,
    REPORTED_FAILURE,
};
use crate::command::LegendaryCommand;
use crate::ctx::{LegendaryCtx, Platform};
use crate::disk::installed::InstalledBefore;
use crate::disk::third_party;
use crate::library;
use crate::parse::progress::Action;
use crate::progress_sink::ProgressSink;
use crate::runner::{run_legendary, RunOptions};

/// `InstallArgs` as the download queue passes them, after the op validated them.
#[derive(Debug, Clone, PartialEq)]
pub struct InstallArgs {
    pub app_name: String,
    /// The base path legendary installs under (an absolute path).
    pub path: String,
    /// The SDL tags to install; absent or empty skips SDL.
    pub sdl_list: Option<Vec<String>>,
    /// `Win32`, `Windows` or `Mac`.
    pub platform_to_install: String,
}

/// The fixed text of an install the TS would have thrown out of (the install rejects).
const FAILED: &str = "legendary_install:failed";

/// The fixed text of an install of an app whose install or update is in flight (91.2-30, D-48 B).
const ALREADY_RUNNING: &str = "legendary_install:already-running";

/// What legendary prints when the download manager cannot allocate its shared memory.
const MEMORY_ERROR: &str = "MemoryError:";

/// Watches the child's stderr for [`MEMORY_ERROR`] as it prints it, and passes every chunk on. The run's result cannot
/// say: for a non-zero exit the runner answers the exit text in place of the captured stderr.
struct MemoryErrorWatch {
    inner: Arc<dyn OutputSink>,
    seen: AtomicBool,
    /// The last bytes of stderr, so the text is found across two chunks.
    tail: Mutex<String>,
}

impl MemoryErrorWatch {
    fn new(inner: Arc<dyn OutputSink>) -> MemoryErrorWatch {
        MemoryErrorWatch {
            inner,
            seen: AtomicBool::new(false),
            tail: Mutex::new(String::new()),
        }
    }

    fn seen(&self) -> bool {
        self.seen.load(Ordering::Acquire)
    }
}

impl OutputSink for MemoryErrorWatch {
    fn chunk(&self, pipe: Pipe, text: &str) {
        if pipe == Pipe::Stderr && !self.seen() {
            let mut tail = self.tail.lock().unwrap_or_else(|e| e.into_inner());
            tail.push_str(text);
            if tail.contains(MEMORY_ERROR) {
                self.seen.store(true, Ordering::Release);
                tail.clear();
            } else {
                let mut keep = tail.len().saturating_sub(MEMORY_ERROR.len() - 1);
                while !tail.is_char_boundary(keep) {
                    keep += 1;
                }
                tail.drain(..keep);
            }
        }
        self.inner.chunk(pipe, text);
    }

    fn spawned(&self, pid: u32) {
        self.inner.spawned(pid);
    }
}

/// A third-party launcher whose installer GameLib fetches.
struct Launcher {
    /// The first log line.
    log: &'static str,
    file: &'static str,
    url: &'static str,
    /// The installer's arguments, run on Windows only.
    args: &'static [&'static str],
    /// The Authenticode signer names its installer may carry (the leaf certificate's simple display name, compared
    /// ASCII case-insensitively), read from the installers the vendor URLs served on 2026-12-20 (D-54 a).
    signers: &'static [&'static str],
}

/// Whether `name` is exactly one of `signers`, ASCII case aside.
fn signer_is_allowed(signers: &[&str], name: &str) -> bool {
    signers
        .iter()
        .any(|signer| signer.eq_ignore_ascii_case(name))
}

const EA: Launcher = Launcher {
    log: "Getting EA App installer",
    file: "EAappInstaller.exe",
    url: "https://origin-a.akamaihd.net/EA-Desktop-Client-Download/installer-releases/EAappInstaller.exe",
    args: &["EAX_LAUNCH_CLIENT=0", "IGNORE_INSTALLED=1"],
    signers: &["Electronic Arts, Inc."],
};

const UBISOFT: Launcher = Launcher {
    log: "Getting Ubisoft installer",
    file: "UbisoftConnectInstaller.exe",
    url: "https://static3.cdn.ubi.com/orbit/launcher_installer/UbisoftConnectInstaller.exe",
    args: &["/S"],
    signers: &["UBISOFT ENTERTAINMENT INC."],
};

/// `LegendaryGame.install`. `Err` is where the TS rejected: the install info's thrown message, a run that could
/// not start, or an installer that could not be started (a fixed text).
pub async fn install(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    args: &InstallArgs,
) -> Result<Status, String> {
    let app_name = args.app_name.as_str();
    let game = game_view(ctx, app_name).map_err(|_| FAILED.to_string())?;
    if let Some(launcher) = &game.third_party {
        if game.is_ea_managed {
            return install_launcher(ctx, &game, &args.platform_to_install, &EA).await;
        }
        if game.is_ubisoft_managed {
            return install_launcher(ctx, &game, &args.platform_to_install, &UBISOFT).await;
        }
        ctx.log(
            Level::Error,
            &format!("Third party app {launcher} not supported"),
        );
        return Ok(Status::error(None));
    }

    // One run per app: the claim is taken before the first run and held to the end of the op, the retry run included
    // (`legendary-install-refuses-an-app-in-flight`). A second install or an update of the app answers the fixed text.
    let claim = claim_abort_id(&ctx.launch, app_name).ok_or_else(|| ALREADY_RUNNING.to_string())?;
    // The op's own runs (the install info pass, the install run, the retry) register under the app name; a read of
    // the same app made from anywhere else while this op is in flight does not (WR-01).
    claim.scope(install_claimed(ctx, host, args)).await
}

/// The body of `install` that runs holding the app's abort claim.
async fn install_claimed(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    args: &InstallArgs,
) -> Result<Status, String> {
    let app_name = args.app_name.as_str();
    let settings = run_settings(ctx).map_err(|_| FAILED.to_string())?;
    let info = library::get_install_info(ctx, host, app_name, &args.platform_to_install).await?;
    let progress = Arc::new(ProgressSink::new(
        ctx,
        app_name,
        Action::Installing,
        manifest_download_size(&info),
    ));
    let sink: Arc<dyn OutputSink> = progress.clone();
    let watch = Arc::new(MemoryErrorWatch::new(sink.clone()));
    let before = InstalledBefore::read(ctx);
    // Every run has its own watch: a line of the first run says nothing about the second.
    let mut watched = WatchedSink::new(Helper::Legendary, watch.clone());

    let mut command = install_command(args, &settings);
    let res = run_legendary(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(app_name.to_string()),
            log_message_prefix: Some(format!("Installing {app_name}")),
            log_targets: vec![log_writer(app_name, "install", settings.disable_logs, true)],
            observe: true,
            skip_error_handler: false,
            ..Default::default()
        },
        host,
        watched.clone(),
    )
    .await;
    progress.finish();
    let mut res = res.map_err(|e| e.text().to_string())?;

    // Try to run the install again with a higher memory limit, once. The run's own stderr is what it printed (the
    // result's is the exit text for a failing exit); an abort is the user's, never retried.
    if res.abort != Some(true) && (watch.seen() || res.stderr.contains(MEMORY_ERROR)) {
        // The second run starts from the record as it was; when that cannot be had, the first run's failure is the
        // answer.
        if !before.put_back(ctx, app_name).await {
            return Ok(failed(ctx, app_name, res.error, watched.heard().disk_full));
        }
        watched = WatchedSink::new(Helper::Legendary, sink);
        command = command.number("--max-shared-memory", 5000.0);
        let again = run_legendary(
            ctx,
            &command,
            RunOptions {
                abort_id: Some(app_name.to_string()),
                log_message_prefix: Some(format!("Installing {app_name}")),
                // The writer the first run used: its rotation is already taken.
                log_targets: vec![log_writer(
                    app_name,
                    "install",
                    settings.disable_logs,
                    false,
                )],
                observe: true,
                skip_error_handler: false,
                ..Default::default()
            },
            host,
            watched.clone(),
        )
        .await;
        progress.finish();
        res = again.map_err(|e| e.text().to_string())?;
    }

    if res.abort == Some(true) {
        return Ok(Status::abort());
    }
    let heard = watched.heard();
    if res.error.is_some() || heard.failed {
        before.put_back(ctx, app_name).await;
        return Ok(failed(ctx, app_name, res.error, heard.disk_full));
    }
    if heard.finished {
        // The line the live gate's evidence scan looks for (`legendary-install-logs-its-end`, D-40): only an install
        // legendary confirmed.
        ctx.log(Level::Info, &format!("Finished installing {app_name}"));
    } else {
        ctx.log(
            Level::Warning,
            &format!("Installed {app_name}, but legendary did not confirm it"),
        );
    }
    // D-48 batch B (91.2-24): the Mac post-steps the TS router ran. Only a native Mac build on a Mac host.
    if ctx.platform == Platform::Mac && args.platform_to_install == "Mac" {
        library::refresh_installed(ctx);
        library::check_installed_mac_arch(ctx, app_name).await;
    }
    Ok(Status {
        unconfirmed: !heard.finished,
        ..Status::done()
    })
}

/// The answer of a failed install: the run's own error text, or [`REPORTED_FAILURE`] for a run that had none, logged
/// unless it names a signal.
fn failed(ctx: &LegendaryCtx, app_name: &str, error: Option<String>, disk_full: bool) -> Status {
    let error = error.unwrap_or_else(|| REPORTED_FAILURE.to_string());
    if !error.contains("signal") {
        ctx.log(
            Level::Error,
            &format!("Failed to install {app_name}: {error}"),
        );
    }
    Status::error(Some(error)).with_cause(disk_full.then_some(FailCause::DiskFull))
}

/// The `LegendaryCommand` of an install: the parameters in the order the TS object held them.
fn install_command(args: &InstallArgs, settings: &RunSettings) -> LegendaryCommand {
    let mut command =
        LegendaryCommand::install(&args.app_name).text("--platform", &args.platform_to_install);
    // An empty path is no `--base-path`: the TS builder dropped the falsy value, and legendary then installs under
    // its own default. The builder no longer drops it (91.1-13), so the call site says so.
    if !args.path.is_empty() {
        command = command.text("--base-path", &args.path);
    }
    let mut command = command.flag("--skip-dlcs").flag("-y");
    if let Some(workers) = settings.max_workers {
        command = command.number("--max-workers", workers);
    }
    if settings.download_no_https {
        command = command.flag("--no-https");
    }
    match args.sdl_list.as_deref() {
        Some(tags) if !tags.is_empty() => command.with_sdl_list(tags.to_vec()),
        _ => command.flag("--skip-sdl"),
    }
}

/// `installEA` and `installUbisoft`, one flow over two launchers.
async fn install_launcher(
    ctx: &LegendaryCtx,
    game: &GameView,
    platform_to_install: &str,
    launcher: &Launcher,
) -> Result<Status, String> {
    ctx.log(Level::Info, launcher.log);
    let redist = &ctx.paths.redist_dir;
    let installer = redist.join(launcher.file);

    if !redist.exists() {
        std::fs::create_dir_all(redist).map_err(|_| FAILED.to_string())?;
    }
    // Whatever is there was not fetched by this install: it goes, and nothing is run if it cannot (D-54 b).
    match std::fs::remove_file(&installer) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => {
            let error = "Could not remove the previous installer".to_string();
            ctx.log(
                Level::Error,
                &format!("Failed to install {}: {error}", game.app_name),
            );
            return Ok(Status::error(Some(error)));
        }
    }
    if let Err(category) = ctx.installer().download(launcher.url, &installer).await {
        // The TS downloader logged the URL and the JS error; this names the category only.
        ctx.log_as(
            Prefix::DownloadManager,
            Level::Error,
            &format!("Downloader: failed to download the installer ({category})"),
        );
        return Ok(Status::error(Some(category)));
    }

    if ctx.platform == Platform::Windows {
        // Only an installer its own vendor signed is run (D-54 a). The category is all that is told: never the
        // signer's name, a path or an OS text.
        let refused = match ctx.installer().signer(&installer).await {
            Ok(name) if signer_is_allowed(launcher.signers, &name) => None,
            Ok(_) => Some("wrong-signer".to_string()),
            Err(category) => Some(category),
        };
        if let Some(category) = refused {
            // Best effort: the next install removes it again before anything else.
            let _ = std::fs::remove_file(&installer);
            let error = format!("Installer signature check failed ({category})");
            ctx.log(
                Level::Error,
                &format!("Failed to install {}: {error}", game.app_name),
            );
            return Ok(Status::error(Some(error)));
        }

        let argv: Vec<String> = launcher.args.iter().map(|a| (*a).to_string()).collect();
        // Only an installer that exited 0 records the title (`legendary-third-party-install-reads-the-exit-code`): 3 is
        // the user's abort, any other code or an installer a signal or a timeout ended is a failed install.
        let failed = match ctx.installer().run(&installer, &argv).await {
            Ok(Some(0)) => None,
            Ok(Some(3)) => return Ok(Status::abort()),
            Ok(Some(code)) => Some(format!("Installer exited with code {code}")),
            Ok(None) => Some("Installer ended without an exit code".to_string()),
            Err(category) => return Err(format!("legendary_install:{category}")),
        };
        if let Some(error) = failed {
            ctx.log(
                Level::Error,
                &format!("Failed to install {}: {error}", game.app_name),
            );
            return Ok(Status::error(Some(error)));
        }
    }

    third_party::add_installed_game(ctx, &game.app_name, platform_to_install);
    ctx.log(
        Level::Info,
        &format!("Finished installing {}", game.app_name),
    );
    Ok(Status::done())
}

#[cfg(test)]
mod tests {
    use gamelib_launch::runner::stream::NullSink;

    use super::*;

    fn watch() -> MemoryErrorWatch {
        MemoryErrorWatch::new(Arc::new(NullSink))
    }

    #[test]
    fn a_memory_error_split_across_chunks_is_seen() {
        let watch = watch();
        watch.chunk(Pipe::Stderr, "Traceback ...\nMemoryEr");
        assert!(!watch.seen());
        watch.chunk(Pipe::Stderr, "ror: Unable to allocate\n");
        assert!(watch.seen());
    }

    #[test]
    fn only_stderr_counts_and_multibyte_text_does_not_panic() {
        let watch = watch();
        watch.chunk(Pipe::Stdout, "MemoryError: not on stderr\n");
        watch.chunk(Pipe::Stderr, "héllo wörld ✓ ✓ ✓ ✓ ✓ ✓ ✓\n");
        assert!(!watch.seen());
        watch.chunk(Pipe::Stderr, "MemoryError: x");
        assert!(watch.seen());
    }

    #[test]
    fn a_launcher_accepts_its_own_signer_name_and_no_other() {
        assert!(signer_is_allowed(EA.signers, "Electronic Arts, Inc."));
        assert!(signer_is_allowed(EA.signers, "ELECTRONIC ARTS, INC."));
        for other in [
            "Electronic Arts",
            "Electronic Arts, Inc. Ltd",
            "",
            "UBISOFT ENTERTAINMENT INC.",
        ] {
            assert!(!signer_is_allowed(EA.signers, other), "{other:?}");
        }
        assert!(signer_is_allowed(
            UBISOFT.signers,
            "UBISOFT ENTERTAINMENT INC."
        ));
        assert!(signer_is_allowed(
            UBISOFT.signers,
            "Ubisoft Entertainment Inc."
        ));
    }
}
