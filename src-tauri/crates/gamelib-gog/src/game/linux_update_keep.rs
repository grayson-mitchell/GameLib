//! A second name (a hard link) for every file of a native Linux game while gogdl may still delete it by mistake.
//!
//! [`super::linux_update_check`] asks GOG first, but gogdl asks again and can get an error then: it deletes the files of its
//! manifest and writes one with no files. The links are made in [`KEEP_DIR`] inside the install folder (the same
//! file system, no data copied) and [`settle`](Keep::settle) puts back what is missing after a run that went wrong.
//!
//! **The links go when the download starts.** gogdl deletes before it downloads, and it replaces a changed file by a rename,
//! so a link kept longer would hold the old version's space. [`KeepSink`] drops them at the first progress line of a
//! run that has not reported a failure.
//!
//! A run that GameLib did not outlive leaves the folder behind; [`recover`] settles it at the next update. A file system
//! without hard links gets no such protection, only the check before the run.

use std::io::{Error, ErrorKind, Result};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use gamelib_core::process::Pipe;
use gamelib_launch::runner::stream::OutputSink;
use gamelib_launch::runner::watched::WatchedSink;
use gamelib_store::json::{self, Json};

use super::proof::LINUX_MANIFEST;

/// The folder of the links, inside the install folder.
const KEEP_DIR: &str = ".gamelib-update-keep";
/// The copy of gogdl's manifest in [`KEEP_DIR`]. Written last, so a folder without it is not complete.
const MANIFEST_COPY: &str = "manifest";
/// The links, under their paths in the install folder.
const FILES: &str = "files";
/// What gogdl's manifest puts in front of a path in the install folder.
const ARCHIVE_ROOT: &str = "data/noarch/";
/// The logger name of gogdl's progress lines. The first comes after the deletions.
const PROGRESS: &str = "[PROGRESS]";

/// The files a manifest lists, as paths in the install folder; `None` when it is not a manifest. A path that would leave the folder is left out.
fn listed(manifest: &[u8]) -> Option<Vec<PathBuf>> {
    let parsed = json::parse(manifest).ok()?;
    let files = parsed.get("files")?.as_array()?;
    Some(
        files
            .iter()
            .filter_map(|file| file.get("file_name").and_then(Json::as_str))
            .filter_map(|name| name.strip_prefix(ARCHIVE_ROOT))
            .map(PathBuf::from)
            .filter(|path| {
                path.components().next().is_some()
                    && path.components().all(|c| matches!(c, Component::Normal(_)))
            })
            .collect(),
    )
}

/// Whether nothing at all is at `path`, not even a broken link.
fn is_absent(path: &Path) -> bool {
    matches!(std::fs::symlink_metadata(path), Err(e) if e.kind() == ErrorKind::NotFound)
}

fn remove_folder(folder: &Path) -> Result<()> {
    match std::fs::remove_dir_all(folder) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// What [`Keep::settle`] found and did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Settled {
    /// How many files were put back.
    pub(crate) restored: usize,
    /// gogdl had left a manifest with no files: the run went wrong, whatever it answered.
    pub(crate) emptied: bool,
}

/// The links of one install folder.
pub(crate) struct Keep {
    install: PathBuf,
}

impl Keep {
    /// Links every file gogdl's manifest lists. `Ok(None)` when there is no manifest or it lists nothing: gogdl then has nothing
    /// to delete. On an error nothing is left behind.
    pub(crate) fn make(install: &Path) -> Result<Option<Keep>> {
        let manifest = match std::fs::read(install.join(LINUX_MANIFEST)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let files = listed(&manifest).unwrap_or_default();
        if files.is_empty() {
            return Ok(None);
        }
        let keep = Keep {
            install: install.to_path_buf(),
        };
        remove_folder(&keep.folder())?;
        if let Err(error) = keep.fill(&files, &manifest) {
            let _ = keep.discard();
            return Err(error);
        }
        Ok(Some(keep))
    }

    fn folder(&self) -> PathBuf {
        self.install.join(KEEP_DIR)
    }

    fn fill(&self, files: &[PathBuf], manifest: &[u8]) -> Result<()> {
        let root = self.folder().join(FILES);
        std::fs::create_dir_all(&root)?;
        for file in files {
            let link = root.join(file);
            if let Some(parent) = link.parent() {
                std::fs::create_dir_all(parent)?;
            }
            match std::fs::hard_link(self.install.join(file), &link) {
                Ok(()) => {}
                // The user removed it, or the manifest names it twice.
                Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::AlreadyExists) => {}
                Err(e) => return Err(e),
            }
        }
        std::fs::write(self.folder().join(MANIFEST_COPY), manifest)
    }

    /// Whether gogdl's manifest lists nothing now, though it did when the links were made.
    fn emptied(&self) -> bool {
        std::fs::read(self.install.join(LINUX_MANIFEST))
            .ok()
            .and_then(|bytes| listed(&bytes))
            .is_some_and(|files| files.is_empty())
    }

    /// Ends the protection after a run. When the run `failed` or left an empty manifest, every missing file is put back first, and
    /// the manifest too when it is empty. On an error the links stay for [`recover`].
    pub(crate) fn settle(self, failed: bool) -> Result<Settled> {
        let emptied = self.emptied();
        let mut restored = 0;
        if failed || emptied {
            let copy = std::fs::read(self.folder().join(MANIFEST_COPY))?;
            let files = listed(&copy).ok_or_else(|| Error::from(ErrorKind::InvalidData))?;
            for file in files {
                let link = self.folder().join(FILES).join(&file);
                let target = self.install.join(&file);
                if is_absent(&link) || !is_absent(&target) {
                    continue;
                }
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::rename(&link, &target)?;
                restored += 1;
            }
            if emptied {
                std::fs::rename(
                    self.folder().join(MANIFEST_COPY),
                    self.install.join(LINUX_MANIFEST),
                )?;
            }
        }
        self.discard()?;
        Ok(Settled { restored, emptied })
    }

    /// Drops the links and leaves the game as it is.
    pub(crate) fn discard(&self) -> Result<()> {
        remove_folder(&self.folder())
    }
}

/// Settles the links of a run that GameLib did not outlive. Only an empty manifest shows that run went wrong; after any
/// other the links are dropped.
pub(crate) fn recover(install: &Path) -> Result<Settled> {
    let keep = Keep {
        install: install.to_path_buf(),
    };
    if is_absent(&keep.folder()) {
        return Ok(Settled::default());
    }
    if is_absent(&keep.folder().join(MANIFEST_COPY)) {
        return keep.discard().map(|()| Settled::default());
    }
    keep.settle(false)
}

/// Passes a run's output on and drops the links once the download has started.
pub(crate) struct KeepSink {
    watched: Arc<WatchedSink>,
    keep: Mutex<Option<Keep>>,
    dropping: Mutex<Option<tokio::task::JoinHandle<Result<()>>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl KeepSink {
    pub(crate) fn new(watched: Arc<WatchedSink>, keep: Option<Keep>) -> Arc<KeepSink> {
        Arc::new(KeepSink {
            watched,
            keep: Mutex::new(keep),
            dropping: Mutex::new(None),
        })
    }

    /// After the run: waits for a drop under way, or settles the links that are still there ([`Keep::settle`]).
    pub(crate) async fn settle(&self, failed: bool) -> Result<Settled> {
        let dropping = lock(&self.dropping).take();
        if let Some(dropping) = dropping {
            return dropping
                .await
                .map_err(Error::other)?
                .map(|()| Settled::default());
        }
        let keep = lock(&self.keep).take();
        match keep {
            Some(keep) => tokio::task::spawn_blocking(move || keep.settle(failed))
                .await
                .map_err(Error::other)?,
            None => Ok(Settled::default()),
        }
    }
}

impl OutputSink for KeepSink {
    fn chunk(&self, pipe: Pipe, text: &str) {
        self.watched.chunk(pipe, text);
        if text.contains(PROGRESS) && !self.watched.heard().failed {
            if let Some(keep) = lock(&self.keep).take() {
                // Waited for in `settle`, so it ends within the update op that holds the app.
                *lock(&self.dropping) = Some(tokio::task::spawn_blocking(move || keep.discard()));
            }
        }
    }

    fn spawned(&self, pid: u32) {
        self.watched.spawned(pid);
    }

    fn helper_spawned(&self, pid: u32) {
        self.watched.helper_spawned(pid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_core::helper_output::Helper;
    use gamelib_launch::runner::stream::NullSink;

    fn manifest(files: &[&str]) -> String {
        let files: Vec<_> = files
            .iter()
            .map(|f| serde_json::json!({ "file_name": format!("{ARCHIVE_ROOT}{f}"), "crc32": 1 }))
            .collect();
        serde_json::json!({ "files": files }).to_string()
    }

    fn game() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("game/data")).unwrap();
        for file in ["start.sh", "game/data/a", "game/b", "save"] {
            std::fs::write(dir.path().join(file), file).unwrap();
        }
        let listed = manifest(&["start.sh", "game/data/a", "game/b", "already-gone"]);
        std::fs::write(dir.path().join(LINUX_MANIFEST), listed).unwrap();
        dir
    }

    fn text(dir: &Path, file: &str) -> Option<String> {
        std::fs::read_to_string(dir.join(file)).ok()
    }

    /// What gogdl does when GOG answers it an error.
    fn delete_all(dir: &Path) {
        for file in ["start.sh", "game/data/a", "game/b"] {
            std::fs::remove_file(dir.join(file)).unwrap();
        }
        std::fs::write(dir.join(LINUX_MANIFEST), r#"{"files": []}"#).unwrap();
    }

    fn assert_whole(dir: &Path, before: &str) {
        for file in ["start.sh", "game/data/a", "game/b", "save"] {
            assert_eq!(text(dir, file).as_deref(), Some(file));
        }
        assert_eq!(text(dir, LINUX_MANIFEST).as_deref(), Some(before));
        assert!(is_absent(&dir.join(KEEP_DIR)));
    }

    #[test]
    fn a_deleted_game_is_put_back_whatever_the_run_answered() {
        for failed in [true, false] {
            let dir = game();
            let before = text(dir.path(), LINUX_MANIFEST).unwrap();
            let keep = Keep::make(dir.path()).unwrap().unwrap();
            delete_all(dir.path());
            let settled = keep.settle(failed).unwrap();
            assert_eq!(
                settled,
                Settled {
                    restored: 3,
                    emptied: true
                }
            );
            assert_whole(dir.path(), &before);
        }
    }

    #[test]
    fn a_good_update_keeps_its_deletions_and_changes() {
        let dir = game();
        let keep = Keep::make(dir.path()).unwrap().unwrap();
        std::fs::remove_file(dir.path().join("game/b")).unwrap();
        std::fs::write(dir.path().join("new"), "2").unwrap();
        std::fs::rename(dir.path().join("new"), dir.path().join("start.sh")).unwrap();
        std::fs::write(dir.path().join(LINUX_MANIFEST), manifest(&["start.sh"])).unwrap();
        assert_eq!(keep.settle(false).unwrap(), Settled::default());
        assert_eq!(text(dir.path(), "start.sh").as_deref(), Some("2"));
        assert_eq!(text(dir.path(), "game/b"), None);
        assert!(is_absent(&dir.path().join(KEEP_DIR)));
    }

    #[test]
    fn a_run_gamelib_did_not_outlive_is_settled_by_its_manifest() {
        let dir = game();
        let before = text(dir.path(), LINUX_MANIFEST).unwrap();
        assert_eq!(recover(dir.path()).unwrap(), Settled::default());

        drop(Keep::make(dir.path()).unwrap());
        assert_eq!(recover(dir.path()).unwrap(), Settled::default());
        assert_whole(dir.path(), &before);

        drop(Keep::make(dir.path()).unwrap());
        delete_all(dir.path());
        assert_eq!(recover(dir.path()).unwrap().restored, 3);
        assert_whole(dir.path(), &before);

        // Links without the manifest copy were never complete.
        std::fs::create_dir_all(dir.path().join(KEEP_DIR).join(FILES)).unwrap();
        assert_eq!(recover(dir.path()).unwrap(), Settled::default());
        assert_whole(dir.path(), &before);
    }

    /// gogdl deletes before its first progress line, so the links go then, unless it has said that it got no game data.
    #[tokio::test]
    async fn the_links_go_when_the_download_starts() {
        const LINE: &str = "[PROGRESS] INFO: = Progress: 0.00 0/10\n";
        const LOST: &str = "[LINUX] ERROR: Could not fetch game data. Check your connection\n";
        for (output, dropped) in [
            (vec!["[LINUX] INFO: Initialized\n", LINE, LINE], true),
            (vec!["[LINUX] INFO: Initialized\n"], false),
            (vec![LOST, LINE], false),
        ] {
            let dir = game();
            let watched = WatchedSink::new(Helper::Gogdl, Arc::new(NullSink));
            let sink = KeepSink::new(watched, Keep::make(dir.path()).unwrap());
            for line in &output {
                sink.chunk(Pipe::Stderr, line);
            }
            assert_eq!(lock(&sink.keep).is_none(), dropped, "{output:?}");
            sink.settle(false).await.unwrap();
            assert!(is_absent(&dir.path().join(KEEP_DIR)), "{output:?}");
        }
    }

    #[test]
    fn a_manifest_path_never_leaves_the_install_folder() {
        let all = manifest(&["../out", "a/../../out", "/etc/passwd", "", "ok/file"]);
        assert_eq!(listed(all.as_bytes()), Some(vec![PathBuf::from("ok/file")]));
        assert_eq!(listed(b"{}"), None);
        assert_eq!(listed(b"no json"), None);
    }

    #[test]
    fn nothing_is_kept_without_a_manifest_that_lists_files() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Keep::make(dir.path()).unwrap().is_none());
        std::fs::write(dir.path().join(LINUX_MANIFEST), r#"{"files": []}"#).unwrap();
        assert!(Keep::make(dir.path()).unwrap().is_none());
        assert!(is_absent(&dir.path().join(KEEP_DIR)));
    }
}
