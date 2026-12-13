//! The `rustInvoke` router (Phase 71, D-04): a flat table of contents, one exhaustive `match` over
//! the generated `RustInvokeChannel` (67-11, D-13) with each arm a one-line call into the domain
//! module that owns the handler. No catch-all arm, so a new channel is a compile error here.

use super::*;

/// Also dispatches `dialog_open` (Phase 30 Plan 03). `app` is threaded through for that arm:
/// the folder picker is reached via the AppHandle, not via `args` — the picked path comes
/// FROM the OS dialog, never INTO it from the renderer/sidecar (T-30-11/T-30-12).
pub(crate) fn dispatch_rust_channel(
    channel: &str,
    args: &[Value],
    app: &AppHandle,
) -> Result<Value, String> {
    // Exhaustive over the generated enum (67-11, D-13): a channel in `RUST_INVOKE_CHANNELS` with no
    // arm below is a compile error, and an unknown wire name never reaches the match.
    let Some(ch) = RustInvokeChannel::from_name(channel) else {
        return Err(format!("rustInvoke:unknown-channel:{channel}"));
    };
    match ch {
        RustInvokeChannel::KeyringGet => rpc_keyring_get(channel, args),
        RustInvokeChannel::KeyringSet => rpc_keyring_set(channel, args),
        RustInvokeChannel::KeyringDelete => rpc_keyring_delete(channel, args),
        RustInvokeChannel::KeyringAvailable => rpc_keyring_available(channel, args),
        RustInvokeChannel::DialogOpen => rpc_dialog_open(args, app),
        RustInvokeChannel::DialogMessage => rpc_dialog_message(args, app),
        RustInvokeChannel::NotificationShow => rpc_notification_show(args, app),
        // Reveal a path in the OS file manager (Phase 33 Plan 04, D-05) via
        // `tauri-plugin-opener`'s `reveal_item_in_dir` (already installed for `open_external`).
        // Backs `platform/index.ts`'s `shell.showItemInFolder()`. The path originates from
        // in-app backend callers, not renderer free-text (T-33-11) -- forwarded to the vetted
        // opener plugin's own scoping, not a raw shell-out.
        //
        // macOS SELECTION FIX (debug session `finder-reveal-no-selection`, 2026-08-23,
        // REQ-34.3-11 item 2 / G1): `reveal_item_in_dir` opens the correct folder 100% of the
        // time, but its selection step is a SEPARATE, systemic macOS/AppKit defect -- see
        // `macos_finder_reselect_workaround` below for the mechanism and evidence. The
        // follow-up call is a no-op on other platforms.
        RustInvokeChannel::ShellShowItemInFolder => {
            shell_open::shell_show_item_in_folder(app, args)
        }
        // Open a path with the default program (Phase 33 Plan 04, D-05) via
        // `tauri-plugin-opener`'s `open_path`. Backs `platform/index.ts`'s `shell.openPath()`.
        // Same path-provenance note as `shell_show_item_in_folder` above (T-33-11).
        RustInvokeChannel::ShellOpenPath => shell_open::shell_open_path(app, args),
        RustInvokeChannel::ClipboardWriteText => rpc_clipboard_write_text(args, app),
        RustInvokeChannel::ClipboardReadText => rpc_clipboard_read_text(app),
        RustInvokeChannel::AppExit => rpc_app_exit(app),
        RustInvokeChannel::AppRelaunch => rpc_app_relaunch(app),
        RustInvokeChannel::AppHide => rpc_app_hide(app),
        RustInvokeChannel::MainWindowRaise => rpc_main_window_raise(app),
        RustInvokeChannel::MainWindowHide => rpc_main_window_hide(app),
        // Windows-only raise of Steam's own window for the adoption note's "Open Steam": a
        // signed-out Steam holds `steam://open/main` until login, so the shell raises the sign-in
        // window itself. A `false` no-op on other platforms.
        RustInvokeChannel::SteamWindowRaise => rpc_steam_window_raise(args),
        RustInvokeChannel::TraySetIcon => rpc_tray_set_icon(args, app),
        RustInvokeChannel::DialogSave => rpc_dialog_save(args, app),
        RustInvokeChannel::HumbleLoginOpen => rpc_humble_login_open(args, app),
        RustInvokeChannel::HumbleLoginCookies => rpc_humble_login_cookies(args, app),
        RustInvokeChannel::HumbleLoginTakeEvents => rpc_humble_login_take_events(args),
        RustInvokeChannel::HumbleLoginClose => rpc_humble_login_close(args, app),
        RustInvokeChannel::HumbleLoginClearCookies => rpc_humble_login_clear_cookies(args, app),
        RustInvokeChannel::HumbleLoginClearStorage => rpc_humble_login_clear_storage(args, app),
        // Humble server-action session (debug humble-library-cloudflare-403): one hidden window,
        // in-page fetch() POSTs, because Cloudflare blocks Next-Action POSTs from non-browser clients.
        RustInvokeChannel::HumbleActionOpen => rpc_humble_action_open(args, app),
        RustInvokeChannel::HumbleActionPost => rpc_humble_action_post(args),
        RustInvokeChannel::HumbleActionClose => rpc_humble_action_close(args),
        // The sidecar's remaining Humble needs (94-29, D-24): the sign-in probe pass, the view's seed and the
        // recompute after a Steam refresh. The renderer's Humble channels are native (the `humble` slice).
        RustInvokeChannel::HumbleSignInProbe => humble_dispatch::rpc_humble_sign_in_probe(args),
        RustInvokeChannel::HumbleIsLoggedIn => humble_dispatch::rpc_humble_is_logged_in(args),
        RustInvokeChannel::HumbleRecomputeOwnership => {
            humble_dispatch::rpc_humble_recompute_ownership(args)
        }
        RustInvokeChannel::HumbleLoginCookiesForDomain => {
            rpc_humble_login_cookies_for_domain(args, app)
        }
        RustInvokeChannel::WakeLockStart => rpc_wake_lock_start(args),
        RustInvokeChannel::WakeLockStop => rpc_wake_lock_stop(args),
        RustInvokeChannel::ScanSteamApiImports => rpc_scan_steam_api_imports(args),
        RustInvokeChannel::ScanSteamDrm => rpc_scan_steam_drm(args),
        RustInvokeChannel::ScanSteamstubSection => rpc_scan_steamstub_section(args),
        RustInvokeChannel::ScanPeImportedDlls => rpc_scan_pe_imported_dlls(args),
        RustInvokeChannel::ScanContainedReal => rpc_scan_contained_real(args),
        RustInvokeChannel::ScanWinemacMetalExports => rpc_scan_winemac_metal_exports(args),
        RustInvokeChannel::SafetyCheckRemoval => rpc_safety_check_removal(args),
        RustInvokeChannel::SafetyRemoveTree => rpc_safety_remove_tree(args),
        RustInvokeChannel::StoreVersionGate => rpc_store_version_gate(args),
        RustInvokeChannel::StoreBackupFile => rpc_store_backup_file(args),
        RustInvokeChannel::StoreReadOnlyNotice => store_native::rpc_read_only_notice(args, app),
        RustInvokeChannel::SteamfilesFindAcf => rpc_steamfiles_find_acf(args),
        RustInvokeChannel::SteamfilesParseValveManifest => {
            rpc_steamfiles_parse_valve_manifest(args)
        }
        RustInvokeChannel::SteamfilesReadAcf => rpc_steamfiles_read_acf(args),
        RustInvokeChannel::SteamfilesReadInstallscript => rpc_steamfiles_read_installscript(args),
        RustInvokeChannel::SteamfilesReadLibraryFolders => {
            rpc_steamfiles_read_library_folders(args)
        }
        RustInvokeChannel::SteamfilesReadLocalconfigBetaKey => {
            rpc_steamfiles_read_localconfig_beta_key(args)
        }
        RustInvokeChannel::SteamfilesReadLoginusersOfflineMode => {
            rpc_steamfiles_read_loginusers_offline_mode(args)
        }
        RustInvokeChannel::SteamfilesReadRunningAppId => rpc_steamfiles_read_running_app_id(args),
        RustInvokeChannel::SteamfilesScanAcfs => rpc_steamfiles_scan_acfs(args),
        RustInvokeChannel::SteamfilesShortcutsApply => rpc_steamfiles_shortcuts_apply(args),
        RustInvokeChannel::SteamfilesShortcutsRead => rpc_steamfiles_shortcuts_read(args),
        RustInvokeChannel::SteampollAcfEnumerateCopies => rpc_steampoll_acf_enumerate_copies(args),
        RustInvokeChannel::SteampollAcfFindOtherManifests => {
            rpc_steampoll_acf_find_other_manifests(args)
        }
        RustInvokeChannel::SteampollAcfReadState => rpc_steampoll_acf_read_state(args),
        RustInvokeChannel::SteampollAcfReadUpdate => rpc_steampoll_acf_read_update(args),
        RustInvokeChannel::SteampollAcfReadUpdateFromDir => {
            rpc_steampoll_acf_read_update_from_dir(args)
        }
        RustInvokeChannel::SteampollAcfRemoveCopy => rpc_steampoll_acf_remove_copy(args),
        RustInvokeChannel::SteampollAcfScanDownloading => rpc_steampoll_acf_scan_downloading(args),
        RustInvokeChannel::SteampollAdoptionRead => rpc_steampoll_adoption_read(args),
        RustInvokeChannel::SteampollAdoptionUnwatch => rpc_steampoll_adoption_unwatch(args),
        RustInvokeChannel::SteampollAdoptionWatch => rpc_steampoll_adoption_watch(args),
        RustInvokeChannel::SteampollBreadcrumbInstalledOnDisk => {
            rpc_steampoll_breadcrumb_installed_on_disk(args)
        }
        RustInvokeChannel::SteampollBridgeFinalized => rpc_steampoll_bridge_finalized(args),
        RustInvokeChannel::SteampollHoldDiscard => rpc_steampoll_hold_discard(args),
        RustInvokeChannel::SteampollHoldDrain => rpc_steampoll_hold_drain(args),
        RustInvokeChannel::SteampollInstallCancelDelegated => {
            rpc_steampoll_install_cancel_delegated(args)
        }
        RustInvokeChannel::SteampollInstallStart => rpc_steampoll_install_start(args),
        RustInvokeChannel::SteampollInstallStop => rpc_steampoll_install_stop(args),
        RustInvokeChannel::SteampollMacArchVerdict => rpc_steampoll_mac_arch_verdict(args),
        RustInvokeChannel::SteampollNextNoticeSeq => rpc_steampoll_next_notice_seq(args),
        RustInvokeChannel::SteampollReadRunningAppId => rpc_steampoll_read_running_app_id(args),
        RustInvokeChannel::SteampollRunningHold => rpc_steampoll_running_hold(args),
        RustInvokeChannel::SteampollRunningLastAppId => rpc_steampoll_running_last_app_id(args),
        RustInvokeChannel::SteampollRunningRelease => rpc_steampoll_running_release(args),
        RustInvokeChannel::SteampollRunningStart => rpc_steampoll_running_start(args),
        RustInvokeChannel::SteampollRunningStop => rpc_steampoll_running_stop(args),
        RustInvokeChannel::SteampollStatus => rpc_steampoll_status(args),
        RustInvokeChannel::SteampollUninstallStart => rpc_steampoll_uninstall_start(args),
        RustInvokeChannel::SteampollUninstallStop => rpc_steampoll_uninstall_stop(args),
        RustInvokeChannel::SteamlibApplyEnrichment => rpc_steamlib_apply_enrichment(args),
        RustInvokeChannel::SteamlibBridgeFailed => rpc_steamlib_bridge_failed(args),
        RustInvokeChannel::SteamlibBridgeInstalled => rpc_steamlib_bridge_installed(args),
        RustInvokeChannel::SteamlibBridgeRunning => rpc_steamlib_bridge_running(args),
        RustInvokeChannel::SteamlibBridgeUninstalled => rpc_steamlib_bridge_uninstalled(args),
        RustInvokeChannel::SteamlibInstallClear => rpc_steamlib_install_clear(args),
        RustInvokeChannel::SteamlibInstallSet => rpc_steamlib_install_set(args),
        RustInvokeChannel::SteamlibMacArch => rpc_steamlib_mac_arch(args),
        RustInvokeChannel::SteamlibReconcile => rpc_steamlib_reconcile(args),
        RustInvokeChannel::SteamlibSessionNative => rpc_steamlib_session_native(args),
        RustInvokeChannel::SteamlibSnapshot => rpc_steamlib_snapshot(args),
        RustInvokeChannel::SteamlibUninstallObserve => rpc_steamlib_uninstall_observe(args),
        RustInvokeChannel::SteamlibUpdateInvalidate => rpc_steamlib_update_invalidate(args),
        RustInvokeChannel::SteamsvcProbeCredential => rpc_steamsvc_probe_credential(args),
        RustInvokeChannel::SteamsvcSessionAcquire => rpc_steamsvc_session_acquire(args),
        RustInvokeChannel::SteamsvcSessionAcquireOpen => rpc_steamsvc_session_acquire_open(args),
        RustInvokeChannel::SteamsvcNoteAuthTrigger => rpc_steamsvc_note_auth_trigger(args),
        RustInvokeChannel::SteamsvcNoteRefreshTrigger => rpc_steamsvc_note_refresh_trigger(args),
        RustInvokeChannel::SteamsvcRefresh => rpc_steamsvc_refresh(args),
        RustInvokeChannel::SteaminstallInstall => rpc_steaminstall_install(args),
        RustInvokeChannel::SteaminstallHandoff => rpc_steaminstall_handoff(args),
        RustInvokeChannel::SteaminstallCancel => rpc_steaminstall_cancel(args),
        RustInvokeChannel::SteaminstallResume => rpc_steaminstall_resume(args),
        RustInvokeChannel::SteaminstallDeleteCancelled => rpc_steaminstall_delete_cancelled(args),
        RustInvokeChannel::SteaminstallQueueHeadInstalled => {
            rpc_steaminstall_queue_head_installed(args)
        }
        RustInvokeChannel::SteaminstallDetectUpdates => rpc_steaminstall_detect_updates(args),
        RustInvokeChannel::SteaminstallUpdateNative => rpc_steaminstall_update_native(args),
        RustInvokeChannel::SteaminstallUpdatePromptPlan => {
            rpc_steaminstall_update_prompt_plan(args)
        }
        RustInvokeChannel::SteaminstallUpdatePromptAnswer => {
            rpc_steaminstall_update_prompt_answer(args)
        }
        RustInvokeChannel::SteaminstallUninstallNative => rpc_steaminstall_uninstall_native(args),
        RustInvokeChannel::SteaminstallValidate => rpc_steaminstall_validate(args),
        RustInvokeChannel::SteaminstallHelperRequest => rpc_steaminstall_helper_request(args),
        RustInvokeChannel::SteaminstallLibraryTargets => rpc_steaminstall_library_targets(args),
        RustInvokeChannel::SteaminstallReadAcfInstalldir => {
            rpc_steaminstall_read_acf_installdir(args)
        }
        RustInvokeChannel::SteaminstallReadAcfInstalledDepots => {
            rpc_steaminstall_read_acf_installed_depots(args)
        }
        RustInvokeChannel::SteaminstallDownloadDepots => rpc_steaminstall_download_depots(args),
        RustInvokeChannel::SteaminstallVerify => rpc_steaminstall_verify(args),
        RustInvokeChannel::SteaminstallSelectFiles => rpc_steaminstall_select_files(args),
        RustInvokeChannel::SteaminstallPrescreen => rpc_steaminstall_prescreen(args),
        RustInvokeChannel::SteaminstallSharedRedist => rpc_steaminstall_shared_redist(args),
        RustInvokeChannel::SteaminstallEstimateUpdate => rpc_steaminstall_estimate_update(args),
        RustInvokeChannel::SteaminstallBridgeUpdateContext => {
            rpc_steaminstall_bridge_update_context(args)
        }
        RustInvokeChannel::SteamlaunchPlay => rpc_steamlaunch_play(args),
        RustInvokeChannel::SteamlaunchLaunchWithoutSteamOnce => {
            rpc_steamlaunch_launch_without_steam_once(args)
        }
        RustInvokeChannel::SteamlaunchStop => rpc_steamlaunch_stop(args),
        RustInvokeChannel::SteamlaunchInstall => rpc_steamlaunch_install(args),
        RustInvokeChannel::SteamlaunchUninstall => rpc_steamlaunch_uninstall(args),
        RustInvokeChannel::SteamlaunchUpdate => rpc_steamlaunch_update(args),
        RustInvokeChannel::SteamlaunchRoute => rpc_steamlaunch_route(args),
        RustInvokeChannel::SteamlaunchDirectLaunchVerdict => {
            rpc_steamlaunch_direct_launch_verdict(args)
        }
        RustInvokeChannel::SteamlaunchEnrich => rpc_steamlaunch_enrich(args),
        RustInvokeChannel::SteamcmAnonProductInfo => rpc_steamcm_anon_product_info(args),
        RustInvokeChannel::SteamcmContentServers => rpc_steamcm_content_servers(args),
        RustInvokeChannel::SteamcmDepotKey => rpc_steamcm_depot_key(args),
        RustInvokeChannel::SteamcmManifestRequestCode => rpc_steamcm_manifest_request_code(args),
        RustInvokeChannel::SteamcmProductInfo => rpc_steamcm_product_info(args),
        RustInvokeChannel::SteamcmSessionRelease => rpc_steamcm_session_release(args),
        RustInvokeChannel::SteamcmStoreAppdetails => rpc_steamcm_store_appdetails(args),
        RustInvokeChannel::SteamcmStoreEnrich => rpc_steamcm_store_enrich(args),
        RustInvokeChannel::InfoRecentAdd => rpc_info_recent_add(args),
        RustInvokeChannel::InfoRecentRemove => rpc_info_recent_remove(args),
        RustInvokeChannel::InfoOverridesGet => rpc_info_overrides_get(args),
        RustInvokeChannel::InfoOverridesGetAll => rpc_info_overrides_get_all(args),
        RustInvokeChannel::InfoOverridesSet => rpc_info_overrides_set(args),
        RustInvokeChannel::InfoOverridesAttach => rpc_info_overrides_attach(args),
        RustInvokeChannel::InfoAnticheatInfo => rpc_info_anticheat_info(args),
        RustInvokeChannel::InfoAnticheatStatus => rpc_info_anticheat_status(args),
        RustInvokeChannel::InfoAnticheatDownload => rpc_info_anticheat_download(args),
        RustInvokeChannel::InfoGogDiscounts => rpc_info_gog_discounts(args),
        RustInvokeChannel::InfoCrossoverRatingMap => rpc_info_crossover_rating_map(args),
        RustInvokeChannel::InfoUmuGet => rpc_info_umu_get(args),
        RustInvokeChannel::InfoWikiGet => rpc_info_wiki_get(args),
        RustInvokeChannel::InfoWikiCacheClear => rpc_info_wiki_cache_clear(args),
        RustInvokeChannel::SteamApiPinResolve => rpc_steam_api_pin_resolve(args),
        RustInvokeChannel::StoreEmbedOpen => rpc_store_embed_open(args, app),
        RustInvokeChannel::StoreEmbedSetBounds => rpc_store_embed_set_bounds(args, app),
        RustInvokeChannel::StoreEmbedHide => rpc_store_embed_hide(args, app),
        RustInvokeChannel::StoreEmbedShow => rpc_store_embed_show(args, app),
        RustInvokeChannel::StoreEmbedClose => rpc_store_embed_close(args, app),
        RustInvokeChannel::StoreEmbedTakeNavEvents => rpc_store_embed_take_nav_events(args, app),
        RustInvokeChannel::StoreEmbedBack => rpc_store_embed_back(args, app),
        RustInvokeChannel::StoreEmbedForward => rpc_store_embed_forward(args, app),
        RustInvokeChannel::StoreEmbedReload => rpc_store_embed_reload(args, app),
        RustInvokeChannel::StoreEmbedNavigate => rpc_store_embed_navigate(args, app),
        RustInvokeChannel::WineReleasesInfoReady => {
            wine_dispatch::rpc_wine_releases_info_ready(args)
        }
        RustInvokeChannel::WineValid => wine_dispatch::rpc_wine_valid(args),
        RustInvokeChannel::WineRunCommand => wine_dispatch::rpc_wine_run_command(args),
        RustInvokeChannel::WineDiscoverAlternatives => {
            wine_dispatch::rpc_wine_discover_alternatives(args)
        }
        RustInvokeChannel::WineDiscoverCrossover => {
            wine_dispatch::rpc_wine_discover_crossover(args)
        }
        RustInvokeChannel::WineDxvkInstallRemove => {
            wine_dispatch::rpc_wine_dxvk_install_remove(args)
        }
        RustInvokeChannel::WineWinetricksApply => wine_dispatch::rpc_wine_winetricks_apply(args),
        RustInvokeChannel::WineWinetricksAvailable => {
            wine_dispatch::rpc_wine_winetricks_available(args)
        }
        RustInvokeChannel::WineWinetricksInstalled => {
            wine_dispatch::rpc_wine_winetricks_installed(args)
        }
        RustInvokeChannel::WineWinetricksInstall => {
            wine_dispatch::rpc_wine_winetricks_install(args)
        }
        RustInvokeChannel::WineRunCommandForGame => {
            wine_dispatch::rpc_wine_run_command_for_game(args)
        }
        RustInvokeChannel::WineToolCall => wine_dispatch::rpc_wine_tool_call(args),
        RustInvokeChannel::EngineSetOnline => engine_dispatch::rpc_engine_set_online(args),
        RustInvokeChannel::EngineBottlePrepare => engine_dispatch::rpc_bottle_prepare(args),
        RustInvokeChannel::EngineBottleCreateFallback => {
            engine_dispatch::rpc_bottle_create_fallback(args)
        }
        RustInvokeChannel::EngineBottleCancelCreate => {
            engine_dispatch::rpc_bottle_cancel_create(args)
        }
        RustInvokeChannel::EngineBottleKillWineserver => {
            engine_dispatch::rpc_bottle_kill_wineserver(args)
        }
        RustInvokeChannel::EngineBottleReapSurvivors => {
            engine_dispatch::rpc_bottle_reap_survivors(args)
        }
        RustInvokeChannel::EngineBottleRemoveCreated => {
            engine_dispatch::rpc_bottle_remove_created(args)
        }
        RustInvokeChannel::EngineBottleRemovePerGame => {
            engine_dispatch::rpc_bottle_remove_per_game(args)
        }
        RustInvokeChannel::EngineBottleReconcileMarker => {
            engine_dispatch::rpc_bottle_reconcile_marker(args)
        }
        RustInvokeChannel::EngineBottleRecordPinned => {
            engine_dispatch::rpc_bottle_record_pinned(args)
        }
        RustInvokeChannel::EngineBottleRecordCrossover => {
            engine_dispatch::rpc_bottle_record_crossover(args)
        }
        RustInvokeChannel::EngineLedgerMarkRunning => {
            engine_dispatch::rpc_ledger_mark_running(args)
        }
        RustInvokeChannel::EngineLedgerMarkStopped => {
            engine_dispatch::rpc_ledger_mark_stopped(args)
        }
        RustInvokeChannel::EngineSelectionClear => engine_dispatch::rpc_selection_clear(args),
        RustInvokeChannel::EngineLaunchSelect => engine_dispatch::rpc_launch_select(args),
        RustInvokeChannel::EngineLaunchEnd => engine_dispatch::rpc_launch_end(args),
        RustInvokeChannel::EngineLaunchSettingsGet => {
            engine_dispatch::rpc_launch_settings_get(args)
        }
        RustInvokeChannel::EngineStateGet => engine_dispatch::rpc_state_get(args),
        RustInvokeChannel::EngineDialogDisplayed => engine_dispatch::rpc_dialog_displayed(args),
        RustInvokeChannel::EngineDecideLaunch => engine_dispatch::rpc_decide_launch(args),
        RustInvokeChannel::EngineDecideCreation => engine_dispatch::rpc_decide_creation(args),
        RustInvokeChannel::EnginePreflightCrossover => {
            engine_dispatch::rpc_preflight_crossover(args)
        }
        RustInvokeChannel::EngineIsCrossoverMissing => {
            engine_dispatch::rpc_is_crossover_missing(args)
        }
        RustInvokeChannel::EngineCxResolveBinDir => engine_dispatch::rpc_cx_resolve_bin_dir(args),
        RustInvokeChannel::EngineStateRecordDecision => {
            engine_dispatch::rpc_state_record_decision(args)
        }
        RustInvokeChannel::EngineStatePublishOverlayNotice => {
            engine_dispatch::rpc_state_publish_overlay_notice(args)
        }
        RustInvokeChannel::EngineStatePublishOverlayExitNotice => {
            engine_dispatch::rpc_state_publish_overlay_exit_notice(args)
        }
        RustInvokeChannel::EngineDeadlineArm => engine_dispatch::rpc_deadline_arm(args),
        RustInvokeChannel::EngineDeadlineCancel => engine_dispatch::rpc_deadline_cancel(args),
        RustInvokeChannel::EngineRunTool => engine_dispatch::rpc_run_tool(args),
        RustInvokeChannel::EngineCancel => engine_dispatch::rpc_cancel(args),
        RustInvokeChannel::EngineResolveToolSettings => {
            engine_dispatch::rpc_resolve_tool_settings(args)
        }
        RustInvokeChannel::EngineNonCrossoverEngine => {
            engine_dispatch::rpc_non_crossover_engine(args)
        }
        RustInvokeChannel::EngineFallbackEnsure => engine_dispatch::rpc_fallback_ensure(args),
        RustInvokeChannel::KnownfixLaunchOverrides => {
            knownfix_dispatch::rpc_knownfix_launch_overrides(args)
        }
        RustInvokeChannel::KnownfixFetchRemote => {
            knownfix_dispatch::rpc_knownfix_fetch_remote(args)
        }
        RustInvokeChannel::KnownfixApplyRegistry => {
            knownfix_dispatch::rpc_knownfix_apply_registry(args)
        }
        RustInvokeChannel::KnownfixResolveOverlayEnv => {
            knownfix_dispatch::rpc_knownfix_resolve_overlay_env(args)
        }
        RustInvokeChannel::KnownfixReportDetected => {
            knownfix_dispatch::rpc_knownfix_report_detected(args)
        }
        RustInvokeChannel::LaunchSetupWrapperEnvVars => {
            launch_dispatch::rpc_launch_setup_wrapper_env_vars(args)
        }
        RustInvokeChannel::LaunchSetupEnvVars => launch_dispatch::rpc_launch_setup_env_vars(args),
        RustInvokeChannel::LaunchSetupWineEnvVars => {
            launch_dispatch::rpc_launch_setup_wine_env_vars(args)
        }
        RustInvokeChannel::LaunchSetupWrappers => launch_dispatch::rpc_launch_setup_wrappers(args),
        RustInvokeChannel::LaunchKnownFixEnv => launch_dispatch::rpc_launch_known_fix_env(args),
        RustInvokeChannel::LaunchVerifyWinePrefix => {
            launch_dispatch::rpc_launch_verify_wine_prefix(args)
        }
        RustInvokeChannel::LaunchEpicServiceOffline => {
            launch_dispatch::rpc_launch_epic_service_offline(args)
        }
        RustInvokeChannel::LaunchPrepare => launch_dispatch::rpc_launch_prepare(args),
        RustInvokeChannel::LaunchPrepareWineBegin => {
            launch_dispatch::rpc_launch_prepare_wine_begin(args)
        }
        RustInvokeChannel::LaunchPrepareWineFinish => {
            launch_dispatch::rpc_launch_prepare_wine_finish(args)
        }
        RustInvokeChannel::LaunchCheckWineBeforeLaunch => {
            launch_dispatch::rpc_launch_check_wine_before_launch(args)
        }
        RustInvokeChannel::LaunchRun => launch_dispatch::rpc_launch_run(args),
        RustInvokeChannel::LaunchFlightBegin => launch_dispatch::rpc_launch_flight_begin(args),
        RustInvokeChannel::LaunchFlightWait => launch_dispatch::rpc_launch_flight_wait(args),
        RustInvokeChannel::LaunchFlightEnd => launch_dispatch::rpc_launch_flight_end(args),
        RustInvokeChannel::LaunchReadoptedAnnounce => {
            launch_dispatch::rpc_launch_readopted_announce(args)
        }
        RustInvokeChannel::LaunchWindowRaise => launch_dispatch::rpc_launch_window_raise(args),
        RustInvokeChannel::LaunchRunnerCall => launch_dispatch::rpc_launch_runner_call(args),
        RustInvokeChannel::LegendaryInstall => legendary_dispatch::rpc_legendary_install(args),
        RustInvokeChannel::LegendaryUpdate => legendary_dispatch::rpc_legendary_update(args),
        RustInvokeChannel::LegendaryLogout => legendary_dispatch::rpc_legendary_logout(args),
        RustInvokeChannel::LegendaryLogin => legendary_dispatch::rpc_legendary_login(args),
        RustInvokeChannel::LegendaryProbe => legendary_dispatch::rpc_legendary_probe(args),
        RustInvokeChannel::LegendaryIsLoggedIn => {
            legendary_dispatch::rpc_legendary_is_logged_in(args)
        }
        RustInvokeChannel::LegendaryLibrarySnapshot => {
            legendary_dispatch::rpc_legendary_library_snapshot(args)
        }
        RustInvokeChannel::LegendaryGamesList => {
            legendary_dispatch::rpc_legendary_op("legendary_games_list", args)
        }
        RustInvokeChannel::LegendaryRepair => {
            legendary_dispatch::rpc_legendary_op("legendary_repair", args)
        }
        RustInvokeChannel::LegendaryUninstall => {
            legendary_dispatch::rpc_legendary_op("legendary_uninstall", args)
        }
        RustInvokeChannel::LegendaryMoveInstall => {
            legendary_dispatch::rpc_legendary_op("legendary_move_install", args)
        }
        RustInvokeChannel::LegendaryImport => {
            legendary_dispatch::rpc_legendary_op("legendary_import", args)
        }
        RustInvokeChannel::LegendarySyncSaves => {
            legendary_dispatch::rpc_legendary_op("legendary_sync_saves", args)
        }
        RustInvokeChannel::LegendaryChangeInstallPath => {
            legendary_dispatch::rpc_legendary_op("legendary_change_install_path", args)
        }
        RustInvokeChannel::LegendaryDefaultSavePath => {
            legendary_dispatch::rpc_legendary_op("legendary_default_save_path", args)
        }
        RustInvokeChannel::LegendaryClearCache => {
            legendary_dispatch::rpc_legendary_op("legendary_clear_cache", args)
        }
        RustInvokeChannel::LegendaryCleanup => {
            legendary_dispatch::rpc_legendary_op("legendary_cleanup", args)
        }
        RustInvokeChannel::LegendaryApplyMacArch => {
            legendary_dispatch::rpc_legendary_op("legendary_apply_mac_arch", args)
        }
        RustInvokeChannel::LegendaryForceUninstall => {
            legendary_dispatch::rpc_legendary_op("legendary_force_uninstall", args)
        }
        RustInvokeChannel::LegendaryLibraryInit => {
            legendary_dispatch::rpc_legendary_op("legendary_library_init", args)
        }
        RustInvokeChannel::LegendaryRefresh => {
            legendary_dispatch::rpc_legendary_op("legendary_refresh", args)
        }
        RustInvokeChannel::LegendaryRefreshInstalled => {
            legendary_dispatch::rpc_legendary_op("legendary_refresh_installed", args)
        }
        RustInvokeChannel::LegendaryGameInfo => {
            legendary_dispatch::rpc_legendary_op("legendary_game_info", args)
        }
        RustInvokeChannel::LegendaryGetInstallInfo => {
            legendary_dispatch::rpc_legendary_op("legendary_get_install_info", args)
        }
        RustInvokeChannel::LegendaryListUpdateable => {
            legendary_dispatch::rpc_legendary_op("legendary_list_updateable", args)
        }
        RustInvokeChannel::LegendaryLaunchOptions => {
            legendary_dispatch::rpc_legendary_op("legendary_launch_options", args)
        }
        RustInvokeChannel::LegendaryExtraInfo => {
            legendary_dispatch::rpc_legendary_op("legendary_extra_info", args)
        }
        RustInvokeChannel::GogLibrarySnapshot => {
            gog_dispatch::rpc_gog_op("gog_library_snapshot", args)
        }
        RustInvokeChannel::GogApplyMacArch => gog_dispatch::rpc_gog_op("gog_apply_mac_arch", args),
        RustInvokeChannel::GogChangePinnedStatus => {
            gog_dispatch::rpc_gog_op("gog_change_pinned_status", args)
        }
        RustInvokeChannel::GogCheckOfflineInstaller => {
            gog_dispatch::rpc_gog_op("gog_check_offline_installer", args)
        }
        RustInvokeChannel::GogExecutable => gog_dispatch::rpc_gog_op("gog_executable", args),
        RustInvokeChannel::GogExtraInfo => gog_dispatch::rpc_gog_op("gog_extra_info", args),
        RustInvokeChannel::GogInstallInfo => gog_dispatch::rpc_gog_op("gog_install_info", args),
        RustInvokeChannel::GogLaunchOptions => gog_dispatch::rpc_gog_op("gog_launch_options", args),
        RustInvokeChannel::GogListUpdateable => {
            gog_dispatch::rpc_gog_op("gog_list_updateable", args)
        }
        RustInvokeChannel::GogProductApi => gog_dispatch::rpc_gog_op("gog_product_api", args),
        RustInvokeChannel::GogRefresh => gog_dispatch::rpc_gog_op("gog_refresh", args),
        RustInvokeChannel::GogRefreshInstalled => {
            gog_dispatch::rpc_gog_op("gog_refresh_installed", args)
        }
        RustInvokeChannel::GogUninstall => gog_dispatch::rpc_gog_op("gog_uninstall", args),
        RustInvokeChannel::GogInstall => gog_dispatch::rpc_gog_op("gog_install", args),
        RustInvokeChannel::GogUpdate => gog_dispatch::rpc_gog_op("gog_update", args),
        RustInvokeChannel::GogMoveInstall => gog_dispatch::rpc_gog_op("gog_move_install", args),
        RustInvokeChannel::GogRepair => gog_dispatch::rpc_gog_op("gog_repair", args),
        RustInvokeChannel::GogImport => gog_dispatch::rpc_gog_op("gog_import", args),
        RustInvokeChannel::GogForceUninstall => {
            gog_dispatch::rpc_gog_op("gog_force_uninstall", args)
        }
        RustInvokeChannel::GogDefaultSavePaths => {
            gog_dispatch::rpc_gog_op("gog_default_save_paths", args)
        }
        RustInvokeChannel::GogSyncSaves => gog_dispatch::rpc_gog_op("gog_sync_saves", args),
        RustInvokeChannel::GogRedistQueueElement => {
            gog_dispatch::rpc_gog_op("gog_redist_queue_element", args)
        }
        RustInvokeChannel::GogProbeSession => gog_dispatch::rpc_gog_op("gog_probe_session", args),
        RustInvokeChannel::GogClearCache => gog_dispatch::rpc_gog_op("gog_clear_cache", args),
        RustInvokeChannel::GogPresenceSettingChanged => {
            gog_dispatch::rpc_gog_op("gog_presence_setting_changed", args)
        }
        RustInvokeChannel::GogAchievements => gog_dispatch::rpc_gog_op("gog_achievements", args),
        RustInvokeChannel::GogAchievementsClear => {
            gog_dispatch::rpc_gog_op("gog_achievements_clear", args)
        }
        RustInvokeChannel::GogPlaytimeGet => gog_dispatch::rpc_gog_op("gog_playtime_get", args),
        RustInvokeChannel::LaunchRunnerKill => launch_dispatch::rpc_launch_runner_kill(args),
        RustInvokeChannel::LaunchRunnerAbort => launch_dispatch::rpc_launch_runner_abort(args),
        RustInvokeChannel::LaunchWineCommand => launch_dispatch::rpc_launch_wine_command(args),
        RustInvokeChannel::LaunchWinePath => launch_dispatch::rpc_launch_wine_path(args),
        RustInvokeChannel::LaunchSpawnAsync => launch_dispatch::rpc_launch_spawn_async(args),
        RustInvokeChannel::LaunchTrackedKill => launch_dispatch::rpc_launch_tracked_kill(args),
        RustInvokeChannel::LaunchTrackedKillAll => {
            launch_dispatch::rpc_launch_tracked_kill_all(args)
        }
        RustInvokeChannel::LaunchGamesRunning => launch_dispatch::rpc_launch_games_running(args),
        RustInvokeChannel::LaunchGamesList => launch_dispatch::rpc_launch_games_list(args),
        RustInvokeChannel::LaunchAskForceUninstall => {
            launch_dispatch::rpc_launch_ask_force_uninstall(args)
        }
        RustInvokeChannel::ShortcutsExist => shortcuts_dispatch::rpc_shortcuts_exist(args),
        RustInvokeChannel::ShortcutsAdd => shortcuts_dispatch::rpc_shortcuts_add(args),
        RustInvokeChannel::ShortcutsRemove => shortcuts_dispatch::rpc_shortcuts_remove(args),
        RustInvokeChannel::ShortcutsSteamAdd => shortcuts_dispatch::rpc_shortcuts_steam_add(args),
        RustInvokeChannel::ShortcutsSteamRemove => {
            shortcuts_dispatch::rpc_shortcuts_steam_remove(args)
        }
        RustInvokeChannel::ShortcutsSteamIsAdded => {
            shortcuts_dispatch::rpc_shortcuts_steam_is_added(args)
        }
        RustInvokeChannel::WindowsShellFolderRead => {
            shortcuts_dispatch::rpc_windows_shell_folder_read(args)
        }
    }
}
