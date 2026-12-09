//! The follow-ups after a bridge update or verify (95.3-06): the Rust twin of `runBridgeUpdateFollowUps`
//! (`bridgeUpdateFollowUps.ts`), built over the install's own step functions (research Pattern 4).
//!
//! The follow-ups are the install's placement tail minus its dead ends and its library flips: the bottle holds an
//! installed game, so a placement problem is a warning, never a reason to remove a bottle, mark the app
//! bridge-failed or call `bridge_installed` (Pitfall 7). Every step is attempted and a failure lands in
//! [`FollowUpReport::errors`] as `<step>: <text>`; the run never stops early. In the TypeScript order:
//!
//! 1. resolve the launch exe (none is the error `resolve-launch-exe: no Windows launch executable resolved`, and
//!    placement and the mode scan are skipped; the redists still run);
//! 2. place the shim (`error` or `shim-not-built` is recorded as `place-shim: <text>`);
//! 3. on a placement: write a carried scan verdict, persist the DRM signal (a CEG signal is written and reported
//!    and the run continues), reconcile the prescreen;
//! 4. the shared redists, through the install's own `redist_step` so the crate's one `allow_logon: Some(true)`
//!    stays where it is (Pitfall 8, T-95.2-30);
//! 5. the launch DRM-wrapper scan and the `mode` verdict, answering `drmPrefetch` (only with an exe).
//!
//! `gamelib_bridge.cfg` needs the live helper port, which only exists at launch, so it is rewritten on every Play
//! and not here.
//!
//! Secret hygiene (T-28-04): the log lines name the app id, a step word and counts. A placement error's text goes
//! into the report (the caller's own copy of it), never into a log.

use std::path::Path;

use serde_json::Value;

use crate::install::flow::{
    drm_signal, log_unrecorded, normalize_placed, reconcile_prescreen, redist_step, resolve_mode,
};
use crate::install::root::resolve_bridge_game_install_root;
use crate::install::InstallCtx;
use crate::place::PlaceArgs;
use crate::ports::BridgeCtx;
use crate::verdict::write_scan_verdict;

/// The shim's two file names: a manifest path that ends in one is a path the update may have replaced.
const SHIM_FILES: [&str; 2] = ["steam_api.dll", "steam_api64.dll"];

/// The bottle settings (or why there are none) the redist pass runs with. The follow-ups pass the engine the
/// driver resolved for them, which is not the install's (`installEngine` is null here).
pub(crate) struct RedistInput<'a> {
    /// The game's bottle settings; `None` skips the redists.
    pub settings: Option<&'a Value>,
    /// Why there are none, for the log.
    pub skipped: Option<&'a str>,
    /// The wineserver's bin directory for the session end, absolute.
    pub wineserver_bin_dir: Option<&'a str>,
}

/// What the follow-ups did.
pub(crate) struct FollowUpReport {
    /// The update replaced a `steam_api` DLL (or was a full reconcile), so the shim may need a handover.
    pub shim_touched: bool,
    /// The redist pass ran and was answered.
    pub redist_ran: bool,
    /// The launch exe resolved, so the DRM-wrapper scan ran (the TypeScript's `drmPrefetched`, which the prefetch
    /// itself, now the TS driver's tail, no longer decides).
    pub drm_scanned: bool,
    /// The DRM prefetch to run: `{ drmWrapper, cegMarkers }` for a `steamclient-layer` title, else `null`.
    pub drm_prefetch: Value,
    /// One `<step>: <text>` per step that failed.
    pub errors: Vec<String>,
}

/// Whether a manifest path names a `steam_api` shim DLL: its base name, either separator, any case, is exactly
/// `steam_api.dll` or `steam_api64.dll` (`isSteamApiDllPath`).
pub fn is_steam_api_dll_path(path: &str) -> bool {
    let normalised = path.replace('\\', "/");
    let base = normalised.rsplit('/').next().unwrap_or_default();
    let lower = base.to_lowercase();
    SHIM_FILES.contains(&lower.as_str())
}

/// Runs the follow-ups for `app` in its per-game `bottle`. Never panics on a port answer; every step is
/// attempted.
pub(crate) fn run_followups(
    bridge: &BridgeCtx,
    ictx: &InstallCtx,
    app: &str,
    bottle: &str,
    redist: RedistInput<'_>,
    full_reconcile: bool,
    changed_paths: &[String],
) -> FollowUpReport {
    let mut report = FollowUpReport {
        shim_touched: full_reconcile || changed_paths.iter().any(|p| is_steam_api_dll_path(p)),
        redist_ran: false,
        drm_scanned: false,
        drm_prefetch: Value::Null,
        errors: Vec::new(),
    };
    let fail = |report: &mut FollowUpReport, step: &str, text: &str| {
        report.errors.push(format!("{step}: {text}"));
        log::warn!("steambridge_update: follow-up {step} failed for {app}");
    };

    let exe = ictx.steps.resolve_launch_exe(app);
    match &exe {
        None => fail(
            &mut report,
            "resolve-launch-exe",
            "no Windows launch executable resolved",
        ),
        Some(exe) => place_and_persist(bridge, ictx, app, bottle, exe, &mut report, fail),
    }

    if redist.settings.is_some() {
        report.redist_ran = redist_step(
            ictx,
            app,
            redist.settings,
            redist.skipped,
            redist.wineserver_bin_dir,
        );
        if !report.redist_ran {
            fail(&mut report, "shared-redists", "failed");
        }
    } else {
        // Logs why it was skipped (the install's own word), and is no failure.
        redist_step(ictx, app, None, redist.skipped, redist.wineserver_bin_dir);
    }

    if let Some(exe) = &exe {
        report.drm_prefetch = resolve_mode(bridge, ictx, app, bottle, exe);
        report.drm_scanned = true;
    }

    log::info!(
        "steambridge_update: follow-ups {app} shimTouched={} redist={} drm={} errors={}",
        report.shim_touched,
        report.redist_ran,
        !report.drm_prefetch.is_null(),
        report.errors.len()
    );
    report
}

/// Places the shim and, for a placement, persists what it found: the scan verdict, the DRM signal, the prescreen.
/// A placement `error` or `shim-not-built` is recorded and nothing else is touched.
fn place_and_persist(
    bridge: &BridgeCtx,
    ictx: &InstallCtx,
    app: &str,
    bottle: &str,
    exe: &str,
    report: &mut FollowUpReport,
    fail: impl Fn(&mut FollowUpReport, &str, &str),
) {
    let install_root = resolve_bridge_game_install_root(&ictx.user_home, bottle, Path::new(exe))
        .and_then(|root| root.to_str().map(str::to_string));
    let placed = normalize_placed(ictx.steps.place_shim(&PlaceArgs {
        app_id: app.to_string(),
        game_exe_path: exe.to_string(),
        bottle_name: Some(bottle.to_string()),
        persisted_interface_versions: None,
        persisted_original_fingerprints: None,
        game_install_root: install_root,
    }));
    match placed["status"].as_str().unwrap_or("error") {
        "shim-not-built" => fail(report, "place-shim", "shim-not-built"),
        "error" => {
            let text = placed["error"].as_str().unwrap_or("error").to_string();
            fail(report, "place-shim", &text);
        }
        _ => {
            if let Some(verdict) = placed.get("verdict").filter(|v| !v.is_null()) {
                log_unrecorded(app, write_scan_verdict(bridge.store.as_ref(), app, verdict));
            }
            // A CEG signal is written and reported and the run carries on: the dead end is the install's alone.
            let _ = drm_signal(bridge, ictx, app, &placed);
            reconcile_prescreen(bridge, app, &placed);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering::SeqCst;
    use std::sync::Arc;

    use serde_json::json;

    use super::*;
    use crate::install::test_fakes::{bridge_ctx_over, Fake, MemStore};

    const NO_EXE: &str = "resolve-launch-exe: no Windows launch executable resolved";

    fn clean_verdict() -> Value {
        json!({
            "status": "clean", "arch": "x64", "missingSymbols": [],
            "interfaceVersions": { "SteamUser": "SteamUser023" }, "stubbedInterfaces": [],
            "shimExportSetVersion": "3", "scannedAt": "2026-11-29T12:00:00.000Z"
        })
    }

    fn settings(app: &str) -> Value {
        json!({ "wineCrossoverBottle": format!("GameLibSteamBridge-{app}") })
    }

    fn run(
        fake: &Arc<Fake>,
        store: &Arc<MemStore>,
        app: &str,
        settings: Option<&Value>,
    ) -> FollowUpReport {
        run_followups(
            &bridge_ctx_over(store.clone()),
            &fake.ctx("darwin"),
            app,
            &format!("GameLibSteamBridge-{app}"),
            RedistInput {
                settings,
                skipped: Some("no engine"),
                wineserver_bin_dir: Some("/opt/bin"),
            },
            false,
            &[],
        )
    }

    fn nothing_removed_or_flipped(fake: &Fake) {
        assert!(
            fake.engine_calls.lock().unwrap().is_empty(),
            "no bottle removal"
        );
        assert!(
            fake.failed.lock().unwrap().is_empty(),
            "no bridge-failed mark"
        );
        assert!(
            fake.installed.lock().unwrap().is_empty(),
            "no bridge_installed"
        );
        assert!(fake.nothing_sent(), "no frame, toast or mark");
    }

    #[test]
    fn a_steam_api_path_is_a_base_name_match_in_either_separator_and_any_case() {
        assert!(is_steam_api_dll_path("Bin\\STEAM_API64.DLL"));
        assert!(is_steam_api_dll_path("game/steam_api.dll"));
        assert!(is_steam_api_dll_path("steam_api64.dll"));
        assert!(!is_steam_api_dll_path("steam_api.dll.bak"));
        assert!(!is_steam_api_dll_path("steam_api64.dll.gamelib-orig"));
        assert!(!is_steam_api_dll_path("steam_api.dll/readme.txt"));
        assert!(!is_steam_api_dll_path(""));
    }

    #[test]
    fn shim_touched_is_a_full_reconcile_or_a_changed_steam_api_path() {
        let app = "820001";
        let touched = |full: bool, paths: &[&str]| {
            let fake = Fake::new();
            let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
            run_followups(
                &bridge_ctx_over(MemStore::with_entries(&[app])),
                &fake.ctx("darwin"),
                app,
                &format!("GameLibSteamBridge-{app}"),
                RedistInput {
                    settings: None,
                    skipped: None,
                    wineserver_bin_dir: None,
                },
                full,
                &paths,
            )
            .shim_touched
        };
        assert!(!touched(false, &[]));
        assert!(!touched(false, &["a/b.dll", "steam_api.dll.bak"]));
        assert!(touched(false, &["x/Steam_Api64.dll"]));
        assert!(touched(true, &[]));
    }

    #[test]
    fn no_launch_exe_is_one_error_no_placement_no_mode_scan_and_the_redist_still_runs() {
        let app = "820002";
        let fake = Fake::new();
        fake.no_exe.store(true, SeqCst);
        let store = MemStore::with_entries(&[app]);
        let settings = settings(app);
        let report = run(&fake, &store, app, Some(&settings));
        assert_eq!(report.errors, vec![NO_EXE.to_string()]);
        assert!(
            fake.place_calls.lock().unwrap().is_empty(),
            "no placement call"
        );
        assert_eq!(fake.redist_calls.lock().unwrap().len(), 1, "the redist ran");
        assert!(report.redist_ran);
        assert_eq!(report.drm_prefetch, Value::Null);
        assert_eq!(store.record(app), None, "no mode scan, so no mode verdict");
        nothing_removed_or_flipped(&fake);
    }

    #[test]
    fn a_shim_not_built_placement_is_a_recorded_warning_and_nothing_is_removed_or_marked() {
        let app = "820003";
        let fake = Fake::new();
        *fake.place_answer.lock().unwrap() = json!({ "status": "shim-not-built", "arch": "x64" });
        let store = MemStore::with_entries(&[app]);
        let settings = settings(app);
        let report = run(&fake, &store, app, Some(&settings));
        assert_eq!(
            report.errors,
            vec!["place-shim: shim-not-built".to_string()]
        );
        assert_eq!(fake.place_calls.lock().unwrap().len(), 1);
        assert!(report.redist_ran, "the run carries on to the redists");
        assert_eq!(
            store.record(app),
            Some(json!({ "mode": "tcp" })),
            "the mode scan still ran; nothing else was persisted"
        );
        nothing_removed_or_flipped(&fake);
    }

    #[test]
    fn a_placement_error_is_recorded_with_its_text() {
        let app = "820004";
        let fake = Fake::new();
        *fake.place_answer.lock().unwrap() =
            json!({ "status": "error", "error": "no write access" });
        let store = MemStore::with_entries(&[app]);
        let report = run(&fake, &store, app, None);
        assert_eq!(
            report.errors,
            vec!["place-shim: no write access".to_string()]
        );
        assert!(!report.redist_ran);
        assert!(fake.redist_calls.lock().unwrap().is_empty());
        nothing_removed_or_flipped(&fake);
    }

    #[test]
    fn a_malformed_placement_reply_is_a_recorded_error() {
        let app = "820005";
        let fake = Fake::new();
        *fake.place_answer.lock().unwrap() = json!({ "unexpected": true });
        let report = run(&fake, &MemStore::with_entries(&[app]), app, None);
        assert_eq!(report.errors.len(), 1);
        assert!(report.errors[0].starts_with("place-shim: "));
    }

    #[test]
    fn a_ceg_placement_writes_the_verdict_reports_the_fix_and_continues_to_the_redists() {
        let app = "820006";
        let fake = Fake::new();
        *fake.place_answer.lock().unwrap() = json!({
            "status": "placed", "verdict": clean_verdict(),
            "drm": { "kind": "ceg", "markers": [".bind"] }
        });
        let store = MemStore::with_entries(&[app]);
        let settings = settings(app);
        let report = run(&fake, &store, app, Some(&settings));
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(
            store.record(app),
            Some(json!({ "scan": clean_verdict(), "drm": "ceg", "mode": "tcp" })),
            "the scan and the ceg verdict, then the mode"
        );
        assert_eq!(
            fake.ceg_reports.lock().unwrap().clone(),
            vec![app.to_string()]
        );
        assert_eq!(
            fake.redist_calls.lock().unwrap().len(),
            1,
            "the run continued"
        );
        assert!(report.redist_ran);
        nothing_removed_or_flipped(&fake);
    }

    #[test]
    fn a_clean_drm_signal_clears_a_stale_ceg_and_a_no_steam_api_placement_reconciles_the_prescreen()
    {
        let app = "820007";
        let fake = Fake::new();
        *fake.place_answer.lock().unwrap() =
            json!({ "status": "no-steam-api", "verdict": clean_verdict(), "drm": null });
        let store = MemStore::with_entries(&[app]);
        store.replace_bridge_record_for_test(app, json!({ "drm": "ceg" }));
        run(&fake, &store, app, None);
        let record = store.record(app).expect("a record");
        assert_eq!(record.get("drm"), None, "the stale ceg is cleared");
        assert_eq!(record["steamApi"], "none", "the prescreen is reconciled");
        assert_eq!(record["scan"], clean_verdict());
    }

    #[test]
    fn the_redist_runs_with_the_installs_one_grant_and_the_drivers_engine_input() {
        let app = "820008";
        let fake = Fake::new();
        let store = MemStore::with_entries(&[app]);
        let settings = settings(app);
        let report = run(&fake, &store, app, Some(&settings));
        assert!(report.redist_ran);
        let calls = fake.redist_calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].app_id, app);
        assert_eq!(calls[0].bottle_settings, settings);
        assert_eq!(calls[0].allow_logon, Some(true));
        assert_eq!(calls[0].wineserver_bin_dir.as_deref(), Some("/opt/bin"));
    }

    #[test]
    fn without_bottle_settings_the_redist_is_skipped_and_not_an_error() {
        let app = "820009";
        let fake = Fake::new();
        let report = run(&fake, &MemStore::with_entries(&[app]), app, None);
        assert!(!report.redist_ran);
        assert!(fake.redist_calls.lock().unwrap().is_empty());
        assert!(report.errors.is_empty(), "{:?}", report.errors);
    }

    #[test]
    fn a_failed_redist_call_is_a_recorded_error_and_redist_ran_is_false() {
        let app = "820010";
        let fake = Fake::new();
        *fake.redist_answer.lock().unwrap() = Err("redist-failed".to_string());
        let settings = settings(app);
        let report = run(&fake, &MemStore::with_entries(&[app]), app, Some(&settings));
        assert!(!report.redist_ran);
        assert_eq!(report.errors, vec!["shared-redists: failed".to_string()]);
    }

    #[test]
    fn the_follow_ups_run_in_the_typescript_order() {
        // resolve, place, redist: the three steps the fake counts, in the order the TypeScript ran them.
        let app = "820011";
        let fake = Fake::new();
        let settings = settings(app);
        run(&fake, &MemStore::with_entries(&[app]), app, Some(&settings));
        assert_eq!(fake.step_calls.load(SeqCst), 3);
        assert_eq!(fake.place_calls.lock().unwrap().len(), 1);
        let place = fake.place_calls.lock().unwrap()[0].clone();
        assert_eq!(
            place.bottle_name.as_deref(),
            Some("GameLibSteamBridge-820011")
        );
        assert_eq!(place.persisted_interface_versions, None);
        assert!(place.game_install_root.is_some());
    }
}
