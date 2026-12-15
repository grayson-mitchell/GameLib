//! The Mac arch sweep of the GOG boot (`scheduleMacArchSweep` of `macArch/recovery.ts` as `GOGLibraryManager.init` calls it, 92-20):
//! the installed native Mac builds without a recorded verdict are probed one at a time, at most [`MAX_SWEEP_PROBES`], and each
//! verdict is recorded in the Mac arch store under `gog:<app>` and applied to the library ([`overlay::apply_mac_arch`]).
//!
//! **The probe is a parameter (Decision 5).** The context has no probe slot, and the production probe belongs to the shell (it
//! runs `lipo` and `file` through `gamelib-proc`, each bounded). The CLI passes none, so the sweep does nothing there. A probe is
//! total: `None` is an inconclusive run (no binary found, a tool that failed or timed out), never a `32` verdict on a failure
//! (the false-flag-safe rule of the TS, T-18-03-03). The verdict reaches the renderer through `apply_mac_arch`'s push; the
//! Windows-reinstall offer for a `32` is the shell's (92-18 Decision 3: `gog_apply_mac_arch` stays verdict-in).
//!
//! The sweep begins at once: the TS waited 20 s after boot so the first screens were not competing with `lipo`, and the shell's
//! boot task owns that delay now, as it does for Epic.

use gamelib_log::{Level, Prefix};
use gamelib_store::host::Origin;
use gamelib_store::json::{Json, Num, Obj};
use gamelib_store::ops::Op;
use gamelib_store::table::row_for_key;
use serde_json::{json, Value};

use crate::ctx::{GogCtx, Platform};
use crate::library::overlay;
use crate::runner::SeamFuture;

/// `MAX_SWEEP_PROBES`: the most titles one sweep probes.
pub const MAX_SWEEP_PROBES: usize = 20;

/// A native Mac build's architecture verdict (`'32' | '64'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacArchVerdict {
    /// An i386-only binary: unrunnable on a current macOS.
    Bits32,
    /// A binary with an x86_64 or arm64 slice.
    Bits64,
}

impl MacArchVerdict {
    /// The text the stores and the renderer carry.
    pub fn as_str(self) -> &'static str {
        match self {
            MacArchVerdict::Bits32 => "32",
            MacArchVerdict::Bits64 => "64",
        }
    }
}

/// What the sweep asks of the machine: the verdict of one installed native build.
pub trait MacArchProbe: Send + Sync {
    /// The verdict of `app_name`'s build installed at `install_path` with launch `executable` (a GOG candidate has none: the
    /// probe finds the binaries under the install path); `None` when the probe could not tell.
    fn verdict<'a>(
        &'a self,
        app_name: &'a str,
        install_path: &'a str,
        executable: Option<&'a str>,
    ) -> SeamFuture<'a, Option<MacArchVerdict>>;
}

/// One installed native Mac build the sweep may probe: the TS `SweepCandidate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub app_name: String,
    pub install_path: String,
    pub title: Option<String>,
}

impl Candidate {
    /// The candidate as the TS object, `title` left out when there is none (an `undefined` is not in a JSON).
    pub fn to_value(&self) -> Value {
        let mut out = serde_json::Map::new();
        out.insert("appName".to_string(), json!(self.app_name));
        out.insert("installPath".to_string(), json!(self.install_path));
        if let Some(title) = &self.title {
            out.insert("title".to_string(), json!(title));
        }
        Value::Object(out)
    }
}

/// `[...installedGames.values()].filter(i => i.platform === 'osx' && i.appName).map(...)`: every installed osx game with an
/// app name, in installed-file order, each with the title the library knows it by.
pub fn candidates(ctx: &GogCtx) -> Vec<Candidate> {
    let state = ctx.library().lock();
    state
        .installed_games
        .values()
        .filter(|record| record.get("platform").and_then(Json::as_str) == Some("osx"))
        .filter_map(|record| {
            let app_name = record
                .get("appName")
                .and_then(Json::as_str)
                .filter(|name| !name.is_empty())?;
            let install_path = record
                .get("install_path")
                .and_then(Json::as_str)
                .unwrap_or_default();
            let title = state
                .library
                .get(app_name)
                .and_then(|entry| entry.get("title"))
                .and_then(Json::as_str)
                .map(str::to_string);
            Some(Candidate {
                app_name: app_name.to_string(),
                install_path: install_path.to_string(),
                title,
            })
        })
        .collect()
}

/// `keyOf('gog', appName)`: where the Mac arch store holds a title's verdict.
fn key_of(app_name: &str) -> String {
    format!("gog:{app_name}")
}

fn open_store(ctx: &GogCtx) -> Option<std::sync::Arc<gamelib_store::host::Store>> {
    let row = row_for_key("store/mac-arch")?;
    let name = row.name.as_deref()?;
    let path = ctx
        .launch
        .engine
        .paths
        .user_data
        .join(&row.dir)
        .join(format!("{name}.json"));
    ctx.launch.engine.host.open_row(row, path).ok()
}

/// `recordedMacArch(deps, 'gog', appName)`: the verdict the Mac arch store holds for the title, when it holds one.
pub fn recorded(ctx: &GogCtx, app_name: &str) -> Option<String> {
    let store = open_store(ctx)?;
    let verdicts = store.get("verdicts")?;
    let entry = verdicts.get(&key_of(app_name))?;
    let verdict = entry.get("mac_arch")?;
    // `!recordedMacArch(...)` in the TS: an empty or non-text entry is no verdict.
    verdict
        .as_str()
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

/// `record(deps, 'gog', appName, verdict)`: the verdict into the `verdicts` object with the time it was found. A store that cannot
/// be opened or written is not worded.
fn record(ctx: &GogCtx, app_name: &str, verdict: MacArchVerdict) {
    let Some(store) = open_store(ctx) else {
        return;
    };
    let mut verdicts = match store.get("verdicts") {
        Some(Json::Obj(verdicts)) => verdicts,
        _ => Obj::new(),
    };
    let mut entry = Obj::new();
    entry.insert_js("mac_arch", Json::Str(verdict.as_str().to_string()));
    entry.insert_js(
        "checkedAt",
        Json::Num(Num::U(ctx.launch.engine.clock.now_ms())),
    );
    verdicts.insert_js(key_of(app_name), Json::Obj(entry));
    let _ = store.apply(
        Op::Set {
            key: "verdicts".to_string(),
            value: Json::Obj(verdicts),
        },
        Origin::Rust,
    );
}

/// The sweep: the candidates with no recorded verdict, at most [`MAX_SWEEP_PROBES`], probed one at a time. A verdict is recorded,
/// applied and logged (`macArch: <app> native build is <32|64>-bit`); an inconclusive probe changes nothing. Answers the verdicts it
/// applied, in order. A host that is not a Mac, no probe and an exit that began all end it at once.
pub async fn sweep(
    ctx: &GogCtx,
    probe: Option<&dyn MacArchProbe>,
) -> Vec<(String, MacArchVerdict)> {
    let mut applied = Vec::new();
    let Some(probe) = probe else {
        return applied;
    };
    if ctx.platform != Platform::Mac {
        return applied;
    }
    let queue: Vec<Candidate> = candidates(ctx)
        .into_iter()
        .filter(|candidate| recorded(ctx, &candidate.app_name).is_none())
        .take(MAX_SWEEP_PROBES)
        .collect();
    let token = ctx.shutdown().token();
    for candidate in queue {
        if token.is_cancelled() {
            break;
        }
        let Some(verdict) = probe
            .verdict(&candidate.app_name, &candidate.install_path, None)
            .await
        else {
            continue;
        };
        record(ctx, &candidate.app_name, verdict);
        overlay::apply_mac_arch(ctx, &candidate.app_name, verdict.as_str());
        ctx.launch.log_sink.general(
            Prefix::Gog,
            Level::Info,
            &format!(
                "macArch: {} native build is {}-bit",
                candidate.app_name,
                verdict.as_str()
            ),
        );
        applied.push((candidate.app_name, verdict));
    }
    applied
}
