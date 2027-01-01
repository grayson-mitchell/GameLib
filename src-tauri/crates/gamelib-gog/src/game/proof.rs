//! Whether gogdl wrote its manifest during a run (quick 261228-8i2). gogdl 1.4.1 prints no success line for an install or an
//! update, so the manifest it writes at the end of one is the proof. Only metadata is read: nothing here writes or deletes a
//! manifest.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::ctx::GogCtx;
use crate::library::manifest::manifest_path;

/// The manifest gogdl keeps in the install folder of a native Linux build.
pub(crate) const LINUX_MANIFEST: &str = ".gogdl-linux-manifest";

/// What tells one write of a file from another: its modification time and length.
type Stamp = (SystemTime, u64);

/// The stamp of `path`; `Ok(None)` when nothing is there, `Err` when it cannot be read.
fn stamp(path: &Path) -> Result<Option<Stamp>, ()> {
    match std::fs::metadata(path) {
        Ok(meta) => Ok(Some((meta.modified().map_err(|_| ())?, meta.len()))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

/// The manifest as it was before a run.
pub(crate) struct ManifestBefore {
    /// `None` when there is nothing to watch: that is no proof.
    watched: Option<(PathBuf, Option<Stamp>)>,
}

impl ManifestBefore {
    /// Remembers `app`'s manifest for a build for `platform` (`osx`, `windows` or `linux`). A Linux build's is in the
    /// install folder, so with no folder there is no proof.
    pub(crate) fn of(
        ctx: &GogCtx,
        app: &str,
        platform: &str,
        install_folder: Option<&str>,
    ) -> ManifestBefore {
        let path = if platform == "linux" {
            install_folder.map(|folder| Path::new(folder).join(LINUX_MANIFEST))
        } else {
            manifest_path(ctx, app)
        };
        ManifestBefore::at(path)
    }

    fn at(path: Option<PathBuf>) -> ManifestBefore {
        ManifestBefore {
            watched: path.and_then(|path| stamp(&path).ok().map(|before| (path, before))),
        }
    }

    /// Whether the file is there now and was absent, or had another time or length.
    pub(crate) fn written_since(&self) -> bool {
        self.watched.as_ref().is_some_and(|(path, before)| {
            stamp(path).is_ok_and(|now| now.is_some() && now != *before)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_is_proof_when_it_appeared_or_changed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("manifest");

        let absent = ManifestBefore::at(Some(file.clone()));
        assert!(!absent.written_since(), "nothing was written");
        std::fs::write(&file, "one").unwrap();
        assert!(absent.written_since(), "it appeared");

        let there = ManifestBefore::at(Some(file.clone()));
        assert!(!there.written_since(), "left as it was");
        std::fs::write(&file, "another").unwrap();
        assert!(there.written_since(), "rewritten");

        let removed = ManifestBefore::at(Some(file.clone()));
        std::fs::remove_file(&file).unwrap();
        assert!(!removed.written_since(), "a removal is no write");

        assert!(!ManifestBefore::at(None).written_since());
    }
}
