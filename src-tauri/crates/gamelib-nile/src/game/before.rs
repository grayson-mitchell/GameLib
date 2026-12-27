//! nile's record and manifest of a game as they were before a run (quick 261228-8i2).
//!
//! nile records a run that lost files as it records a good one: it writes `manifests/<app id>.raw` first and `installed.json`
//! second, and exits 0. So when GameLib finds that a run failed, it corrects both. What to do follows from the operation,
//! never from what was on disk when it started: a quit between nile's record and GameLib's check leaves the record and the
//! manifest of a broken game, and putting those back would keep it recorded for good.
//!
//! - **A failed install** is forgotten ([`RunBefore::forget`]): the record goes first, then the manifest, also when both were
//!   there before. A manifest that a kill leaves behind makes the next install say "up to date"; the check then fails it and
//!   removes the manifest.
//! - **A failed update** gets both back ([`RunBefore::put_back`]): the new manifest is removed, the old record is written and
//!   the old manifest comes last. A stop in between leaves an old record without a manifest, and nile then takes every file
//!   again. The other order could leave the old files with the new manifest, which reads as up to date.
//! - **A Verify** gets both back too ([`RunBefore::put_back_after_verify`]), the manifest first: `nile verify` brings the files
//!   of the installed version and then stores the newest version's manifest and size.
//!
//! Each order is one that a kill may cut anywhere. No game file is touched: the one file ever removed is nile's `.raw` of the
//! app, at [`crate::ctx::NilePaths::manifest`].

use std::io::ErrorKind;

use gamelib_log::Level;
use gamelib_store::atomic::{write_atomic, Durability};
use gamelib_store::json::Json;
use serde_json::json;

use crate::ctx::NileCtx;
use crate::library::install_info::install_state;
use crate::library::load::{
    read_installed_file, record_id, refresh_installed, write_installed_file, InstalledFile,
};
use crate::library::log;

/// What one step did to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Unchanged,
    Changed,
    Failed,
}

/// The step a write of `installed.json` was.
fn written(done: bool) -> Step {
    if done {
        Step::Changed
    } else {
        Step::Failed
    }
}

/// The game's record, the whole list of records and the bytes of the manifest, read before a run. Reading it logs nothing.
pub struct RunBefore {
    app: String,
    /// Every record of `installed.json`; `None` when the file could not be read.
    records: Option<Vec<Json>>,
    /// The bytes of the game's `.raw`; `None` when there was none, or it could not be read.
    manifest: Option<Vec<u8>>,
}

impl RunBefore {
    pub fn read(ctx: &NileCtx, app: &str) -> RunBefore {
        let records = match read_installed_file(&ctx.paths.installed_json) {
            InstalledFile::Missing => Some(Vec::new()),
            InstalledFile::Records(records) => Some(records),
            InstalledFile::Corrupt => None,
        };
        RunBefore {
            app: app.to_string(),
            records,
            manifest: ctx
                .paths
                .manifest(app)
                .and_then(|path| std::fs::read(path).ok()),
        }
    }

    /// The bytes of the game's manifest before the run.
    pub fn manifest(&self) -> Option<&[u8]> {
        self.manifest.as_deref()
    }

    /// The end of a failed update: the record and the manifest as they were. Only what differs is written, and a step that
    /// fails stops the rest.
    pub fn put_back(&self, ctx: &NileCtx) {
        let steps: [fn(&RunBefore, &NileCtx) -> Step; 3] = [
            RunBefore::remove_changed_manifest,
            RunBefore::restore_record,
            RunBefore::restore_manifest,
        ];
        self.run_steps(ctx, &steps);
    }

    /// The end of every Verify: the installed version's manifest and then the record as they were. Where there was no
    /// manifest, none is removed.
    pub fn put_back_after_verify(&self, ctx: &NileCtx) {
        let steps: [fn(&RunBefore, &NileCtx) -> Step; 2] =
            [RunBefore::restore_manifest, RunBefore::restore_record];
        self.run_steps(ctx, &steps);
    }

    /// Runs `steps` in order up to the first that fails, and reads the installed map again.
    fn run_steps(&self, ctx: &NileCtx, steps: &[fn(&RunBefore, &NileCtx) -> Step]) {
        for step in steps {
            if step(self, ctx) == Step::Failed {
                self.gave_up(ctx);
                break;
            }
        }
        refresh_installed(ctx);
    }

    /// Whether the `.raw` holds what it held before the run.
    fn manifest_unchanged(&self, ctx: &NileCtx) -> bool {
        ctx.paths
            .manifest(&self.app)
            .and_then(|path| std::fs::read(path).ok())
            == self.manifest
    }

    fn remove_changed_manifest(&self, ctx: &NileCtx) -> Step {
        if self.manifest_unchanged(ctx) {
            return Step::Unchanged;
        }
        self.remove_manifest(ctx)
    }

    fn restore_manifest(&self, ctx: &NileCtx) -> Step {
        if self.manifest_unchanged(ctx) {
            return Step::Unchanged;
        }
        let (Some(path), Some(bytes)) = (ctx.paths.manifest(&self.app), &self.manifest) else {
            return Step::Unchanged;
        };
        match write_atomic(&path, bytes, Durability::Synced) {
            Ok(()) => Step::Changed,
            Err(_) => Step::Failed,
        }
    }

    /// Puts the game's record back where it is in `installed.json` as it is now. A file that cannot be read is replaced by
    /// the list from before. When that list could not be read, nobody knows the record, and the step fails.
    fn restore_record(&self, ctx: &NileCtx) -> Step {
        let Some(before) = &self.records else {
            return Step::Failed;
        };
        let was = before
            .iter()
            .find(|record| record_id(record) == Some(&self.app));
        let now = match read_installed_file(&ctx.paths.installed_json) {
            InstalledFile::Missing => Vec::new(),
            InstalledFile::Records(records) => records,
            InstalledFile::Corrupt => {
                return written(write_installed_file(ctx, before.clone()));
            }
        };
        let at = now
            .iter()
            .position(|record| record_id(record) == Some(&self.app));
        if at.map(|at| &now[at]) == was {
            return Step::Unchanged;
        }
        let mut records = now;
        match (at, was) {
            (Some(at), Some(was)) => records[at] = was.clone(),
            (None, Some(was)) => records.push(was.clone()),
            (Some(at), None) => {
                records.remove(at);
            }
            (None, None) => {}
        }
        written(write_installed_file(ctx, records))
    }

    /// The end of every failed install: the game is not recorded and nile holds no manifest of it. With neither of them there,
    /// nothing is written, sent or logged.
    pub fn forget(&self, ctx: &NileCtx) {
        let mut record = self.drop_record(ctx);
        let manifest = self.remove_manifest(ctx);
        // On a full disk the record can only be written once the manifest's space is free.
        if record == Step::Failed {
            record = self.drop_record(ctx);
        }
        self.finish(ctx, &[record, manifest]);
    }

    /// Takes the game's record out of `installed.json` as it is now. A file that cannot be read is replaced by the list from
    /// before without this game, and left alone when that could not be read either.
    fn drop_record(&self, ctx: &NileCtx) -> Step {
        let others = |records: &[Json]| -> Vec<Json> {
            records
                .iter()
                .filter(|record| record_id(record) != Some(&self.app))
                .cloned()
                .collect()
        };
        let kept = match read_installed_file(&ctx.paths.installed_json) {
            InstalledFile::Missing => return Step::Unchanged,
            InstalledFile::Records(records) => {
                let kept = others(&records);
                if kept.len() == records.len() {
                    return Step::Unchanged;
                }
                kept
            }
            InstalledFile::Corrupt => match &self.records {
                Some(before) => others(before),
                None => return Step::Failed,
            },
        };
        written(write_installed_file(ctx, kept))
    }

    fn remove_manifest(&self, ctx: &NileCtx) -> Step {
        let Some(path) = ctx.paths.manifest(&self.app) else {
            return Step::Unchanged;
        };
        match std::fs::remove_file(path) {
            Ok(()) => Step::Changed,
            Err(error) if error.kind() == ErrorKind::NotFound => Step::Unchanged,
            Err(_) => Step::Failed,
        }
    }

    fn gave_up(&self, ctx: &NileCtx) {
        log(
            ctx,
            Level::Error,
            &format!("Could not correct the installed record of {}", self.app),
        );
    }

    /// One line for a step that failed, and the game shown as not installed when anything was done to it.
    fn finish(&self, ctx: &NileCtx, steps: &[Step]) {
        if steps.contains(&Step::Failed) {
            self.gave_up(ctx);
        }
        if steps.iter().any(|step| *step != Step::Unchanged) {
            show_not_installed(ctx, &self.app);
        }
    }
}

/// The library after the game's record was taken out: the installed map is read again, the entry says not installed, the
/// cached install info is dropped and the renderer reloads.
pub(super) fn show_not_installed(ctx: &NileCtx, app: &str) {
    refresh_installed(ctx);
    install_state(ctx, app, false);
    ctx.emitter().emit("refreshLibrary", vec![json!("nile")]);
}
