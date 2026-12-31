//! Steam's own save folders (Auto-Cloud) for a bridged game (quick 261231-ia7).
//!
//! Steam syncs some games by folder: the developer lists folders and file patterns, and Steam copies the files. Mac
//! Steam looks in its own places (`steamapps/common/<game>`, `~/Library/Application Support/...`), and a bridged game
//! keeps its saves in its bottle. So GameLib copies between the two, around Steam's own sync:
//!
//! 1. The launch download ([`crate::helper::cloud_sync`]) brings Steam's folder up to date.
//! 2. [`ProdSaveSync::before_game`] compares both copies and copies what changed, before the game starts. When both
//!    changed the player is asked.
//! 3. After play [`ProdSaveSync::after_game`] copies the game's changes to Steam's folder, while the helper is still up.
//! 4. The helper ends, Steam sees the game exit and uploads.
//!
//! Nothing is copied unless the download finished ([`crate::helper::cloud_sync::CloudVerdict::is_ready`]). A sync that
//! was missed (a quit, a crash, a launch offline) is made up by step 2 of the next launch, because the record of the
//! last sync still says which side changed. No save is ever deleted, on either side.
//!
//! Log lines carry the app id and counts, never a path or a file name (T-28-04).

pub mod rules;
pub mod sync;

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_steamfiles::library::{find_acf, read_library_folders};
use gamelib_steamfiles::readers::read_loginusers_current_id64;
use gamelib_steaminstall::bridge_facts::{bottle_dir, find_bridge_install_bottle};

use crate::launch_exe::bridge_install_dir;
use crate::ports::BridgeCtx;
use crate::session::ports::{SaveSync, SaveSyncOutcome, SaveSyncStart};
use crate::session::registry::Generation;
use crate::session::server_watch::off_runtime;
use crate::verdict::read_bridge_verdict;
use rules::{GameRoot, SaveFolder, SteamRoot};
use sync::{plan, Backups, Base, Choice, Copied, Folder};

const REGISTRANT: &str = "steambridge-auto-cloud";
/// How often a wait for the player's answer looks for a Stop or a quit.
const ASK_POLL: Duration = Duration::from_millis(250);
/// The first SteamID64 of an individual account: an id less this is the account number.
const STEAM_ID64_BASE: u64 = 76_561_197_960_265_728;

/// Asks the player which saves to keep.
pub trait ClashPrompt: Send + Sync + 'static {
    /// Blocking, until an answer. `None`: play without syncing, also for a dismissed or failed dialog.
    fn ask(&self, title: &str) -> Option<Choice>;
}

/// Where one game's sync reads and writes.
struct Places {
    folders: Vec<Folder>,
    steam_id: String,
    record: PathBuf,
    backups: Backups,
}

/// The user's folder in a bottle: CrossOver's fixed name, else the one user a Wine prefix holds.
fn bottle_user(bottle: &Path) -> Option<PathBuf> {
    let users = bottle.join("drive_c").join("users");
    let crossover = users.join("crossover");
    if crossover.is_dir() {
        return Some(crossover);
    }
    let mut found: Vec<PathBuf> = std::fs::read_dir(users)
        .ok()?
        .flatten()
        .filter(|e| !e.file_name().eq_ignore_ascii_case("Public"))
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    (found.len() == 1).then(|| found.remove(0))
}

/// Mac Steam's folder of the game: in the library that holds its Mac build, else in the first library, where Steam puts
/// the cloud files of a game it has not installed.
fn steam_install_dir(steam: &Path, app_id: &str, installdir: &str) -> PathBuf {
    let own = steam.join("steamapps");
    let mut libraries = vec![own.to_string_lossy().into_owned()];
    for path in read_library_folders(&own.join("libraryfolders.vdf")).paths {
        libraries.push(
            Path::new(&path)
                .join("steamapps")
                .to_string_lossy()
                .into_owned(),
        );
    }
    find_acf(&libraries, app_id)
        .steamapps_dir
        .map_or(own, PathBuf::from)
        .join("common")
        .join(installdir)
}

/// `path` with Steam's account placeholders filled in, `None` when it names one this code does not know.
fn filled(path: &str, steam_id: u64) -> Option<String> {
    let account = steam_id.checked_sub(STEAM_ID64_BASE)?;
    let path = path
        .replace("{64BitSteamID}", &steam_id.to_string())
        .replace("{Steam3AccountID}", &account.to_string());
    (!path.contains(['{', '}'])).then_some(path)
}

fn under(root: PathBuf, path: &str) -> PathBuf {
    path.split('/')
        .filter(|s| !s.is_empty())
        .fold(root, |at, segment| at.join(segment))
}

/// The game's save folders, `None` for a game with none to sync (or whose places cannot be told).
fn places(inner: &Inner, app_id: &str) -> Option<Places> {
    let (user_home, app_folder) = (inner.user_home.as_path(), inner.app_folder.as_path());
    let ctx = (inner.bridge)()?;
    let verdict = read_bridge_verdict(ctx.store.as_ref(), app_id)?;
    let rules: Vec<SaveFolder> = verdict.save_folders.filter(|f| !f.is_empty())?;
    let steam = user_home
        .join("Library")
        .join("Application Support")
        .join("Steam");
    let Some(steam_id) = read_loginusers_current_id64(&steam.join("config").join("loginusers.vdf"))
    else {
        log::warn!("auto-cloud: appId {app_id}: the Steam account is not known, saves not synced");
        return None;
    };
    let bottle = bottle_dir(user_home, &find_bridge_install_bottle(user_home, app_id)?);
    let install = bridge_install_dir(&ctx, app_id)?;
    let installdir = install.file_name()?.to_string_lossy().into_owned();
    let user = bottle_user(&bottle);
    let mut folders = Vec::new();
    for rule in rules {
        let steam_root = match rule.steam_root {
            SteamRoot::Install => steam_install_dir(&steam, app_id, &installdir),
            SteamRoot::AppSupport => user_home.join("Library").join("Application Support"),
            SteamRoot::Documents => user_home.join("Documents"),
            SteamRoot::Home => user_home.to_path_buf(),
        };
        let in_user = |segments: &[&str]| {
            Some(
                segments
                    .iter()
                    .fold(user.clone()?, |at, segment| at.join(segment)),
            )
        };
        let game_root = match rule.game_root {
            GameRoot::Install => Some(install.clone()),
            GameRoot::Documents => in_user(&["Documents"]),
            GameRoot::Local => in_user(&["AppData", "Local"]),
            GameRoot::LocalLow => in_user(&["AppData", "LocalLow"]),
            GameRoot::Roaming => in_user(&["AppData", "Roaming"]),
            GameRoot::SavedGames => in_user(&["Saved Games"]),
        };
        // All or nothing: a set of saves copied in part may not load.
        let (Some(game_root), Some(steam_path), Some(game_path)) = (
            game_root,
            filled(&rule.steam_path, steam_id),
            filled(&rule.game_path, steam_id),
        ) else {
            log::warn!(
                "auto-cloud: appId {app_id}: a save folder has no known place, saves not synced"
            );
            return None;
        };
        folders.push(Folder {
            steam: under(steam_root, &steam_path),
            game: under(game_root, &game_path),
            rule,
        });
    }
    Some(Places {
        folders,
        steam_id: steam_id.to_string(),
        record: app_folder
            .join("steam-bridge")
            .join("auto-cloud")
            .join(format!("{app_id}.json")),
        backups: Backups {
            root: app_folder
                .join("save-backups")
                .join("steam-cloud")
                .join(app_id),
        },
    })
}

struct Inner {
    shutdown: Shutdown,
    user_home: PathBuf,
    app_folder: PathBuf,
    prompt: Box<dyn ClashPrompt>,
    /// The bridge context, looked up at the call.
    bridge: Box<dyn Fn() -> Option<Arc<BridgeCtx>> + Send + Sync>,
    /// One comparison or copy at a time.
    working: Mutex<()>,
    /// The sessions whose saves go out after play.
    live: Mutex<HashMap<String, Generation>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// [`SaveSync`] over the disk.
pub struct ProdSaveSync {
    inner: Arc<Inner>,
}

impl ProdSaveSync {
    pub fn new(
        shutdown: Shutdown,
        user_home: PathBuf,
        app_folder: PathBuf,
        prompt: Box<dyn ClashPrompt>,
    ) -> ProdSaveSync {
        ProdSaveSync {
            inner: Arc::new(Inner {
                shutdown,
                user_home,
                app_folder,
                prompt,
                bridge: Box::new(crate::current),
                working: Mutex::new(()),
                live: Mutex::new(HashMap::new()),
            }),
        }
    }
}

enum Asked {
    Answer(Option<Choice>),
    Cancelled,
}

/// The player's answer. The dialog runs on a thread of its own that nothing waits for, so a Stop or a quit ends the
/// wait at once; the late answer of a dialog left open is dropped.
fn ask(inner: &Arc<Inner>, title: &str, cancelled: &dyn Fn() -> bool) -> Asked {
    let (tx, rx) = channel();
    let (asker, title) = (inner.clone(), title.to_string());
    let started = std::thread::Builder::new()
        .name("steambridge-save-choice".to_string())
        .spawn(move || {
            let _ = tx.send(asker.prompt.ask(&title));
        });
    if started.is_err() {
        return Asked::Answer(None);
    }
    loop {
        if cancelled() {
            return Asked::Cancelled;
        }
        match rx.recv_timeout(ASK_POLL) {
            Ok(answer) => return Asked::Answer(answer),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Asked::Answer(None),
        }
    }
}

fn failed(app_id: &str, when: &str, error: &io::Error) {
    // The kind only: an io error's own text can carry a path.
    log::warn!(
        "auto-cloud: appId {app_id}: the saves were not copied {when} play ({:?})",
        error.kind()
    );
}

fn told(app_id: &str, when: &str, copied: Copied) {
    log::info!(
        "auto-cloud: appId {app_id}: {when} play, {} save file(s) copied to the game and {} to Steam's folder",
        copied.to_game,
        copied.to_steam
    );
}

fn sync_before(inner: &Arc<Inner>, start: &SaveSyncStart) -> SaveSyncOutcome {
    let app_id = start.app_id.as_str();
    let cancelled = || inner.shutdown.token().is_cancelled() || !(start.still_current)();
    let Some(at) = places(inner, app_id) else {
        return SaveSyncOutcome::Nothing;
    };
    let mut choice = None;
    let done = loop {
        let working = lock(&inner.working);
        let plan = match plan(&at.folders, Base::read(&at.record), &at.steam_id) {
            Ok(plan) => plan,
            Err(e) => break Err(e),
        };
        if !plan.needs_choice || choice.is_some() {
            break plan.apply(choice, true, &at.backups, &at.record, &cancelled);
        }
        drop(working);
        log::info!(
            "auto-cloud: appId {app_id}: both copies of the saves changed, asking the player"
        );
        match ask(inner, &start.title, &cancelled) {
            // The saves are compared again: either copy can change while the question is open.
            Asked::Answer(Some(answer)) => choice = Some(answer),
            Asked::Answer(None) => {
                log::info!("auto-cloud: appId {app_id}: playing without syncing the saves");
                return SaveSyncOutcome::Declined;
            }
            Asked::Cancelled => return SaveSyncOutcome::Declined,
        }
    };
    match done {
        Ok(copied) => {
            told(app_id, "before", copied);
            lock(&inner.live).insert(app_id.to_string(), start.generation);
            SaveSyncOutcome::Synced
        }
        Err(e) => {
            failed(app_id, "before", &e);
            SaveSyncOutcome::Failed
        }
    }
}

fn sync_after(inner: &Inner, app_id: &str) {
    let Some(at) = places(inner, app_id) else {
        return;
    };
    let cancelled = || inner.shutdown.token().is_cancelled();
    let _working = lock(&inner.working);
    let done = plan(&at.folders, Base::read(&at.record), &at.steam_id)
        .and_then(|plan| plan.apply(None, false, &at.backups, &at.record, &cancelled));
    match done {
        Ok(copied) => told(app_id, "after", copied),
        Err(e) => failed(app_id, "after", &e),
    }
}

impl SaveSync for ProdSaveSync {
    fn before_game(&self, start: SaveSyncStart) -> BoxFuture<SaveSyncOutcome> {
        let was_live = {
            let mut live = lock(&self.inner.live);
            let was = live.remove(&start.app_id).is_some();
            // The same run of the game under a new session: its saves still go out when it ends.
            if was && start.game_running {
                live.insert(start.app_id.clone(), start.generation);
            }
            was
        };
        if start.game_running || !start.cloud_ready {
            let kept = was_live && start.game_running;
            return Box::pin(async move {
                if kept {
                    SaveSyncOutcome::Synced
                } else {
                    SaveSyncOutcome::Nothing
                }
            });
        }
        let inner = self.inner.clone();
        let work = off_runtime(&self.inner.shutdown, REGISTRANT, move || {
            sync_before(&inner, &start)
        });
        Box::pin(async move { work.await.unwrap_or(SaveSyncOutcome::Failed) })
    }

    fn after_game(&self, app_id: &str, generation: Generation) -> BoxFuture<bool> {
        {
            let mut live = lock(&self.inner.live);
            if live.get(app_id) != Some(&generation) {
                return Box::pin(async { false });
            }
            live.remove(app_id);
        }
        let (inner, app_id) = (self.inner.clone(), app_id.to_string());
        let work = off_runtime(&self.inner.shutdown, REGISTRANT, move || {
            sync_after(&inner, &app_id)
        });
        Box::pin(async move { work.await.is_ok() })
    }
}

#[cfg(test)]
mod tests;
