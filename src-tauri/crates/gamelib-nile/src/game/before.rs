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
//!
//! Each order is one that a kill may cut anywhere. No game file is touched: the one file ever removed is nile's `.raw` of the
//! app, at [`crate::ctx::NilePaths::manifest`].

use std::io::ErrorKind;

use gamelib_log::Level;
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

/// The game's record, the whole list of records and the bytes of the manifest, read before a run. Reading it logs nothing.
pub struct RunBefore {
    app: String,
    /// Every record of `installed.json`; `None` when the file could not be read.
    records: Option<Vec<Json>>,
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
        }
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
        if write_installed_file(ctx, kept) {
            Step::Changed
        } else {
            Step::Failed
        }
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

    /// One line for a step that failed, and the game shown as not installed when anything was done to it.
    fn finish(&self, ctx: &NileCtx, steps: &[Step]) {
        if steps.contains(&Step::Failed) {
            log(
                ctx,
                Level::Error,
                &format!("Could not correct the installed record of {}", self.app),
            );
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
