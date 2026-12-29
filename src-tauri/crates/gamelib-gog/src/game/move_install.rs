//! `GOGGame.moveInstall` (games.ts 1027-1059) over `GOGLibrary.changeGameInstallPath` (library.ts 1092-1153): the runner-agnostic
//! mover of `gamelib-launch` (`move_on_unix`, `move_on_windows`) over this title, then the record of the new path.
//!
//! The title's recorded install path and the parent folder the caller chose go to the mover (rsync with `mv -f` as the
//! fallback, or robocopy). A move that failed answers `{ status: 'error', error }` and logs `Error moving <title> to <path>
//! <error>`; one that worked records the new path ([`record_install_path`]: the installed record and the library entry) and,
//! for a Windows build on a host that can run it, runs `setup` again without the redistributables (games.ts:1052-1057). A setup
//! that fails then is a warning and the move still answers done (`gog-move-setup-failure-is-a-warning`); one a retry can cure
//! also takes the game out of the bottle's `installed_games` ([`super::setup_retry`]). The renderer is sent
//! `progressUpdate` messages with status `moving` while rsync or robocopy runs.
//!
//! **The old folder is removed through `gamelib-safety`**, not `rm -rf` (`gog-move-old-folder-delete-through-safety`): what the
//! request sees is the caller's census joined with the GOG installs this crate holds ([`super::uninstall::joined_known`]), the
//! caller's protected roots and the home floor. A caller that could not read the census sends `knownInstalls: null` and the
//! delete is refused (the move still answers done, as the TS ignored `rm`'s result). No log line names a folder
//! (`gog-move-logs-name-no-path`).
//!
//! When the new path cannot be recorded (the game left the library or the installed list while the files moved, or
//! `installed.json` refused the write) the files are moved back through the same mover and the op answers an error
//! (`gog-move-undoes-when-the-record-fails`): a move never leaves the files where the record does not point. The TS logged the
//! failure and answered done with the files in the new folder.
//!
//! [`record_install_path`] is also what `gog_change_install_path` records with, for a game the user moved by hand. That op
//! asks first whether the folder is the game's own ([`super::own_folder`]); a move does not, it records the folder it filled.

use std::ffi::OsStr;
use std::path::Path;
use std::sync::Arc;

use gamelib_launch::move_install::{
    move_on_unix, move_on_windows, scrub_paths, MoveInput, MoveOutcome, MoveSink, MoveSpawner,
    RemovalGuard, PROGRESS_UPDATE,
};
use gamelib_launch::runner::call_runner::{claim_abort_id, join_path};
use gamelib_log::{Level, Prefix};
use gamelib_safety::safe_path::fold_key;
use gamelib_store::json::Json;
use serde_json::Value;

use super::install::log;
use super::setup_retry::settle_setup_mark;
use super::uninstall::{
    folds_case, installed_list, is_app, joined_known, protected_roots, RemovalInputs,
};
use super::{InstallPorts, Status};
use crate::ctx::{GogCtx, Platform};
use crate::library::overlay::{game_info, refresh_installed};
use crate::library::reads::game_info_or_stub;
use crate::library::{installed_edit, write_installed};
use crate::setup::{setup, SetupError, SetupGameInfo, SetupInstall, SetupRequest};

/// The fixed text of an rsync, mv or robocopy that could not be started (the TS rejected with the OS's text).
pub const COULD_NOT_START: &str = "gog_move_install:could-not-start";

/// The mover's log lines and renderer messages, written through the context.
struct CtxMoveSink {
    ctx: GogCtx,
}

impl MoveSink for CtxMoveSink {
    fn log(&self, level: Level, prefix: Prefix, text: &str) {
        self.ctx.launch.log_sink.general(prefix, level, text);
    }

    fn progress(&self, payload: Value) {
        self.ctx.emitter().emit(PROGRESS_UPDATE, vec![payload]);
    }
}

/// Why the new install path could not be recorded (`changeGameInstallPath` logged and returned).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordFailure {
    /// The library holds no entry for the game.
    NoGameData,
    /// The game has no record in `installed.json`.
    NotInstalled,
    /// `installed.json` refused the write.
    NotWritten,
}

impl RecordFailure {
    /// The fixed words of a failure, for the answer and the log (no path, no title).
    pub fn text(self) -> &'static str {
        match self {
            RecordFailure::NoGameData => "the game is not in the library",
            RecordFailure::NotInstalled => "the game is not in the installed list",
            RecordFailure::NotWritten => "installed.json could not be written",
        }
    }
}

/// A new install path set against the game it is for.
pub(crate) struct Placement {
    /// The library's folder name of the game, when it has one (it is filled when the install info is read).
    pub(crate) folder_name: Option<String>,
    /// Whether the installed build is the Linux one.
    pub(crate) linux_build: bool,
    /// The path as it is recorded.
    pub(crate) path: String,
    /// `installed.json`'s list, and the place of the game's record in it.
    installed: Vec<Json>,
    at: usize,
}

/// Looks the game up and completes `new_install_path`. On a Mac install the game's folder name is appended unless the path
/// already ends with it, in any case on a platform that folds case (D-35-19-16): the caller that hands the raw parent the user picked (a directory picker cannot select
/// a `.app`) and the mover, which has already completed the path, both get a path that ends with the folder name. The name is
/// the library's, else the last part of the recorded path; with neither, the path stays as given. Completing a completed path
/// changes nothing. Writes nothing.
pub(crate) fn place_install_path(
    ctx: &GogCtx,
    app: &str,
    new_install_path: &str,
) -> Result<Placement, RecordFailure> {
    let Some(cached) = game_info(ctx, app) else {
        log(
            ctx,
            Level::Error,
            "Changing game install path failed: Game data couldn't be found",
        );
        return Err(RecordFailure::NoGameData);
    };
    let folder_name = cached
        .get("folder_name")
        .and_then(Json::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_string);
    let installed = installed_list(ctx);
    let Some(at) = installed.iter().position(|record| is_app(record, app)) else {
        log(
            ctx,
            Level::Error,
            &format!("Changing game install path failed: {app} not in installed store"),
        );
        return Err(RecordFailure::NotInstalled);
    };
    let platform_is_mac = cached
        .get("install")
        .and_then(|install| install.get("platform"))
        .and_then(Json::as_str)
        == Some("osx")
        || installed[at].get("platform").and_then(Json::as_str) == Some("osx");
    let linux_build = installed[at].get("platform").and_then(Json::as_str) == Some("linux");
    let name = folder_name.clone().or_else(|| {
        let recorded = installed[at].get("install_path").and_then(Json::as_str)?;
        Path::new(recorded)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
    });
    // As the platform compares names: a folder that differs from the name in case only is that folder.
    let folded = |name: &OsStr| fold_key(Path::new(name), folds_case(ctx));
    let path = match name {
        Some(name)
            if platform_is_mac
                && !Path::new(new_install_path)
                    .file_name()
                    .is_some_and(|last| folded(last) == folded(name.as_ref())) =>
        {
            join_path(false, new_install_path, &name)
        }
        _ => new_install_path.to_string(),
    };
    Ok(Placement {
        folder_name,
        linux_build,
        path,
        installed,
        at,
    })
}

/// `GOGLibrary.changeGameInstallPath(appName, newInstallPath)`: the installed record and the library entry point at the new
/// folder, completed as [`place_install_path`] completes it. It does not look at the disk. A write `installed.json` refuses is
/// a failure, and the library keeps the old path.
pub fn record_install_path(
    ctx: &GogCtx,
    app: &str,
    new_install_path: &str,
) -> Result<(), RecordFailure> {
    let _edit = installed_edit();
    let Placement {
        path,
        mut installed,
        at,
        ..
    } = place_install_path(ctx, app, new_install_path)?;
    if let Json::Obj(record) = &mut installed[at] {
        record.insert_js("install_path", Json::Str(path));
    }
    if !write_installed(ctx, installed) {
        return Err(RecordFailure::NotWritten);
    }
    refresh_installed(ctx);
    Ok(())
}

/// One run of the platform's mover.
async fn run_mover(
    ctx: &GogCtx,
    mover: &dyn MoveSpawner,
    sink: &Arc<dyn MoveSink>,
    input: &MoveInput<'_>,
) -> Result<MoveOutcome, String> {
    if ctx.platform == Platform::Windows {
        move_on_windows(mover, sink, input).await
    } else {
        move_on_unix(mover, sink, input).await
    }
    .map_err(|_| COULD_NOT_START.to_string())
}

/// The fixed text of a move of an app whose install, update, repair, import, move or uninstall is in flight
/// (`gog-lifecycle-refuses-an-app-in-flight`).
pub const ALREADY_RUNNING: &str = "gog_move_install:already-running";

/// `GOGGame.moveInstall(newInstallPath)`: `new_install_path` is the parent folder the files move into. `Err` is where the TS
/// rejected (a fixed text), or the app is in flight; the files may then have moved.
pub async fn move_install(
    ctx: &GogCtx,
    app: &str,
    new_install_path: &str,
    inputs: &RemovalInputs,
    mover: &dyn MoveSpawner,
    ports: &InstallPorts,
) -> Result<Status, String> {
    let claim = claim_abort_id(&ctx.launch, app).ok_or_else(|| ALREADY_RUNNING.to_string())?;
    claim
        .scope(move_claimed(
            ctx,
            app,
            new_install_path,
            inputs,
            mover,
            ports,
        ))
        .await
}

/// The body of `move_install` that runs holding the app's abort claim.
async fn move_claimed(
    ctx: &GogCtx,
    app: &str,
    new_install_path: &str,
    inputs: &RemovalInputs,
    mover: &dyn MoveSpawner,
    ports: &InstallPorts,
) -> Result<Status, String> {
    let game = game_info_or_stub(ctx, app);
    let title = match game.get("title") {
        Some(Json::Str(title)) => title.clone(),
        _ => String::new(),
    };
    let old_install_path = game
        .get("install")
        .and_then(|install| install.get("install_path"))
        .and_then(Json::as_str)
        .map(str::to_string);
    let was_windows_build = game
        .get("install")
        .and_then(|install| install.get("platform"))
        .and_then(Json::as_str)
        == Some("windows");
    let settings = ports.steps.game_settings(app);
    log(ctx, Level::Info, &format!("Moving {title} to <path>"));

    // What the delete may not take: the user's home, the app's own folder, the other installs the caller knows. The mover adds
    // the destination and the folder the user chose.
    let guard = RemovalGuard {
        self_key: format!("gog:{app}"),
        same_game: Vec::new(),
        known_installs: joined_known(ctx, app, &inputs.known_installs),
        known_titles: inputs.known_titles.clone(),
        protected_roots: protected_roots(ctx, &inputs.protected_roots),
        trust_root: None,
    };
    let input = MoveInput {
        app_name: app,
        runner: "gog",
        title: &title,
        install_path: old_install_path.as_deref(),
        new_install_path,
        guard: &guard,
        app_folder: &ctx.launch.engine.paths.app_folder,
        putting_back: false,
    };
    let sink: Arc<dyn MoveSink> = Arc::new(CtxMoveSink { ctx: ctx.clone() });
    let outcome = run_mover(ctx, mover, &sink, &input).await?;

    let installed_at = match outcome {
        MoveOutcome::Error { error } => {
            let old = old_install_path.as_deref().unwrap_or_default();
            let scrubbed = scrub_paths(&error, &[old, new_install_path]);
            log(
                ctx,
                Level::Error,
                &format!("Error moving {title} to <path> {scrubbed}"),
            );
            return Ok(Status::error(Some(error)));
        }
        MoveOutcome::Done { install_path } => install_path,
    };
    // The new path could not be recorded: the files go back, and the answer says so (`gog-move-undoes-when-the-record-fails`).
    if let Err(failure) = record_install_path(ctx, app, &installed_at) {
        let old = old_install_path.as_deref().unwrap_or_default();
        return Ok(undo_move(ctx, mover, &sink, &input, (old, &installed_at), failure).await);
    }

    let prefix_exists = settings
        .get("winePrefix")
        .and_then(Value::as_str)
        .is_some_and(|prefix| !prefix.is_empty() && Path::new(prefix).exists());
    // The move is done once the files are moved and the path recorded: a setup failure after that is reported, not the
    // move's answer (WR-28, as install does).
    if was_windows_build && (ctx.platform == Platform::Windows || prefix_exists) {
        let result = run_setup(ctx, app, ports).await;
        if let Err(error) = &result {
            log(
                ctx,
                Level::Warning,
                &format!(
                    "Failed to run setup instructions on move for {title} Error: {}",
                    error.category()
                ),
            );
        }
        // A setup owed another run gives up its mark, so the next Play runs it (WR-30).
        settle_setup_mark(ctx, app, &settings, result.err());
    }
    Ok(Status::done())
}

/// `setup(deps, id, undefined, false)`: the setup of the moved install, without the redistributables.
async fn run_setup(ctx: &GogCtx, app: &str, ports: &InstallPorts) -> Result<(), SetupError> {
    let game_value = game_info_or_stub(ctx, app).to_value();
    let request = SetupRequest {
        app_name: app.to_string(),
        game_info: serde_json::from_value::<SetupGameInfo>(game_value.clone()).ok(),
        install_info: serde_json::from_value::<SetupInstall>(game_value["install"].clone()).ok(),
        install_redist: false,
        windows_paths: ports.windows_paths,
    };
    setup(ctx, &*ports.steps, &*ports.elevated, request)
        .await
        .map(|_| ())
}

/// The folder `path` lies in, as the platform writes it (Node's `dirname`): the last separator and what follows are cut, a
/// root stays a root.
fn parent_of(windows: bool, path: &str) -> String {
    let is_sep = |c: char| c == '/' || (windows && c == '\\');
    let trimmed = path.trim_end_matches(is_sep);
    match trimmed.rfind(is_sep) {
        None => ".".to_string(),
        Some(0) => trimmed[..1].to_string(),
        Some(at) if windows && trimmed[..at].ends_with(':') => trimmed[..=at].to_string(),
        Some(at) => trimmed[..at].to_string(),
    }
}

/// The new path could not be recorded: the files go back to `old` through the same mover (the new folder is now the source,
/// and the old folder's parent the chosen folder), and the answer is an error. When the files cannot be moved back either, the
/// answer names both folders so the user knows where they are (it is the caller's; no log line carries them).
async fn undo_move(
    ctx: &GogCtx,
    mover: &dyn MoveSpawner,
    sink: &Arc<dyn MoveSink>,
    forward: &MoveInput<'_>,
    (old, new): (&str, &str),
    failure: RecordFailure,
) -> Status {
    let back_parent = parent_of(ctx.platform == Platform::Windows, old);
    let back = MoveInput {
        app_name: forward.app_name,
        runner: forward.runner,
        title: forward.title,
        install_path: Some(new),
        new_install_path: &back_parent,
        guard: forward.guard,
        app_folder: forward.app_folder,
        putting_back: true,
    };
    let result = run_mover(ctx, mover, sink, &back).await;
    let title = forward.title;
    let why = failure.text();
    match result {
        Ok(MoveOutcome::Done { .. }) => {
            log(
                ctx,
                Level::Error,
                &format!(
                    "Error moving {title} to <path> GOG could not record the new install path; the files were moved back"
                ),
            );
            Status::error(Some(format!(
                "Could not record the new install path ({why}); the files are back in the old folder"
            )))
        }
        failed => {
            let cause = match failed {
                Ok(MoveOutcome::Error { error }) => error,
                Err(text) => text,
                Ok(MoveOutcome::Done { .. }) => String::new(),
            };
            let scrubbed = scrub_paths(&cause, &[old, new, back_parent.as_str()]);
            log(
                ctx,
                Level::Error,
                &format!(
                    "Error moving {title} to <path> GOG could not record the new install path and the files could not be moved back: {scrubbed}"
                ),
            );
            Status::error(Some(format!(
                "Could not record the new install path ({why}) and could not move the files back: they are in {new} (the old folder was {old})"
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parent_of;

    #[test]
    fn the_parent_is_the_folder_the_install_lies_in() {
        assert_eq!(parent_of(false, "/g/games/Game.app"), "/g/games");
        assert_eq!(parent_of(false, "/g/games/Game.app/"), "/g/games");
        assert_eq!(parent_of(false, "/Game.app"), "/");
        assert_eq!(parent_of(false, "Game.app"), ".");
        assert_eq!(parent_of(true, "C:\\Games\\Game"), "C:\\Games");
        assert_eq!(parent_of(true, "C:\\Game"), "C:\\");
        assert_eq!(parent_of(true, "C:/Games/Game"), "C:/Games");
    }
}
