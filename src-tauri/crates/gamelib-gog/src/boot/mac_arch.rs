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

/// One installed native build's arch check, the step the sweep takes per title and the download manager takes after a finished
/// install: `app_name`'s build at `install_path` is probed, and a verdict is recorded, applied to the library and logged
/// (`macArch: <app> native build is <32|64>-bit`). A verdict the title already holds is overwritten: a fresh install may be a
/// newer build. An inconclusive probe changes nothing, and a host that is not a Mac probes nothing. Answers the verdict it applied.
pub async fn check_installed(
    ctx: &GogCtx,
    probe: &dyn MacArchProbe,
    app_name: &str,
    install_path: &str,
) -> Option<MacArchVerdict> {
    if ctx.platform != Platform::Mac {
        return None;
    }
    let verdict = probe.verdict(app_name, install_path, None).await?;
    record(ctx, app_name, verdict);
    overlay::apply_mac_arch(ctx, app_name, verdict.as_str());
    ctx.launch.log_sink.general(
        Prefix::Gog,
        Level::Info,
        &format!(
            "macArch: {app_name} native build is {}-bit",
            verdict.as_str()
        ),
    );
    Some(verdict)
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
        let Some(verdict) =
            check_installed(ctx, probe, &candidate.app_name, &candidate.install_path).await
        else {
            continue;
        };
        applied.push((candidate.app_name, verdict));
    }
    applied
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use gamelib_launch::runner::stream::LaunchLogSink;
    use gamelib_log::TargetBatch;
    use gamelib_testutil::FakeHome;

    use super::*;
    use crate::progress_sink::observed;

    const APP: &str = "1207658930";

    /// Answers `verdict` and records what it was asked.
    struct Scripted {
        asked: Mutex<Vec<(String, String)>>,
        verdict: Option<MacArchVerdict>,
    }

    impl Scripted {
        fn answering(verdict: Option<MacArchVerdict>) -> Scripted {
            Scripted {
                asked: Mutex::new(Vec::new()),
                verdict,
            }
        }
    }

    impl MacArchProbe for Scripted {
        fn verdict<'a>(
            &'a self,
            app_name: &'a str,
            install_path: &'a str,
            _executable: Option<&'a str>,
        ) -> SeamFuture<'a, Option<MacArchVerdict>> {
            self.asked
                .lock()
                .unwrap()
                .push((app_name.to_string(), install_path.to_string()));
            let verdict = self.verdict;
            Box::pin(async move { verdict })
        }
    }

    #[derive(Default)]
    struct Lines(Mutex<Vec<String>>);

    impl LaunchLogSink for Lines {
        fn stamp(&self) -> (u64, i32) {
            (0, 0)
        }
        fn submit(&self, _batches: Vec<TargetBatch>) {}
        fn general(&self, _prefix: Prefix, _level: Level, msg: &str) {
            self.0.lock().unwrap().push(msg.to_string());
        }
    }

    fn ctx_over(home: &FakeHome, platform: Platform) -> (GogCtx, Arc<Lines>) {
        let lines = Arc::new(Lines::default());
        let mut ctx = observed::ctx_logging(home.root(), lines.clone());
        ctx.platform = platform;
        ctx.library().lock().library.insert(
            APP.to_string(),
            Json::from(json!({ "app_name": APP, "runner": "gog" })),
        );
        (ctx, lines)
    }

    fn applied_to_library(ctx: &GogCtx) -> Option<String> {
        let state = ctx.library().lock();
        let entry = state.library.get(APP)?;
        Some(entry.get("mac_arch")?.as_str()?.to_string())
    }

    fn check(ctx: &GogCtx, probe: &Scripted) -> Option<MacArchVerdict> {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(check_installed(ctx, probe, APP, "/games/oracle"))
    }

    #[test]
    fn a_verdict_is_recorded_applied_and_logged() {
        let home = FakeHome::new("gog-mac-arch-check-64-");
        let (ctx, lines) = ctx_over(&home, Platform::Mac);
        let probe = Scripted::answering(Some(MacArchVerdict::Bits64));
        assert_eq!(check(&ctx, &probe), Some(MacArchVerdict::Bits64));
        assert_eq!(
            *probe.asked.lock().unwrap(),
            vec![(APP.to_string(), "/games/oracle".to_string())]
        );
        assert_eq!(recorded(&ctx, APP).as_deref(), Some("64"));
        assert_eq!(applied_to_library(&ctx).as_deref(), Some("64"));
        assert!(lines
            .0
            .lock()
            .unwrap()
            .contains(&format!("macArch: {APP} native build is 64-bit")));
    }

    #[test]
    fn a_recorded_verdict_is_probed_again_and_overwritten() {
        let home = FakeHome::new("gog-mac-arch-check-again-");
        let (ctx, _lines) = ctx_over(&home, Platform::Mac);
        record(&ctx, APP, MacArchVerdict::Bits32);
        let probe = Scripted::answering(Some(MacArchVerdict::Bits64));
        assert_eq!(check(&ctx, &probe), Some(MacArchVerdict::Bits64));
        assert_eq!(recorded(&ctx, APP).as_deref(), Some("64"));
    }

    #[test]
    fn an_inconclusive_probe_changes_nothing() {
        let home = FakeHome::new("gog-mac-arch-check-none-");
        let (ctx, lines) = ctx_over(&home, Platform::Mac);
        let probe = Scripted::answering(None);
        assert_eq!(check(&ctx, &probe), None);
        assert_eq!(probe.asked.lock().unwrap().len(), 1);
        assert_eq!(recorded(&ctx, APP), None);
        assert_eq!(applied_to_library(&ctx), None);
        assert!(!lines
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|line| line.starts_with("macArch:")));
    }

    #[test]
    fn a_host_that_is_not_a_mac_probes_nothing() {
        for platform in [Platform::Linux, Platform::Windows] {
            let home = FakeHome::new("gog-mac-arch-check-other-");
            let (ctx, _lines) = ctx_over(&home, platform);
            let probe = Scripted::answering(Some(MacArchVerdict::Bits32));
            assert_eq!(check(&ctx, &probe), None);
            assert!(probe.asked.lock().unwrap().is_empty());
            assert_eq!(recorded(&ctx, APP), None);
        }
    }
}
