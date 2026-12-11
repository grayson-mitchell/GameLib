/**
 * Phase 67 D-13: the 45 rustInvoke args schemas (44 + main_window_hide, quick 261108-kpc). Key-set equality is the runtime twin of the
 * `satisfies Record<RustInvokeChannel, ...>` compile-time check, the shared wire fixtures prove
 * the schemas accept exactly what the sidecar emits, and JSON Schema conversion proves each
 * schema stays inside what `meta/genIpcContract.ts` can consume.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { z } from 'zod'
import { defined } from 'backend/testUtils/indexed'
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import {
  RUST_ENGINE_BOTTLE_REMOVE_BRIDGE,
  RUST_HUMBLE_ACTION_CLOSE,
  RUST_HUMBLE_ACTION_OPEN,
  RUST_HUMBLE_ACTION_POST,
  RUST_INFO_WIKI_CACHE_CLEAR,
  RUST_INFO_WIKI_GET,
  RUST_INVOKE_CHANNELS,
  RUST_LAUNCH_FLIGHT_BEGIN,
  RUST_LAUNCH_FLIGHT_END,
  RUST_LAUNCH_FLIGHT_WAIT,
  RUST_LAUNCH_GAMES_LIST,
  RUST_LAUNCH_READOPTED_ANNOUNCE,
  RUST_LAUNCH_RUN,
  RUST_LAUNCH_WINDOW_RAISE,
  RUST_SHORTCUTS_ADD,
  RUST_SHORTCUTS_EXIST,
  RUST_SHORTCUTS_REMOVE,
  RUST_SHORTCUTS_STEAM_ADD,
  RUST_SHORTCUTS_STEAM_IS_ADDED,
  RUST_SHORTCUTS_STEAM_REMOVE,
  RUST_STEAMBRIDGE_BOTTLE_DISCARD,
  RUST_STEAMBRIDGE_BOTTLE_PROVISION,
  RUST_STEAMBRIDGE_BOTTLE_PROVISION_CANCEL,
  RUST_STEAMBRIDGE_BOTTLE_SETTLE,
  RUST_STEAMBRIDGE_BOTTLE_STOP,
  RUST_STEAMBRIDGE_CHANNELS,
  RUST_STEAMBRIDGE_HELPER_ENSURE,
  RUST_STEAMBRIDGE_HELPER_HOSTING,
  RUST_STEAMBRIDGE_HELPER_STOP,
  RUST_STEAMBRIDGE_INSTALL,
  RUST_STEAMBRIDGE_INSTALL_FINISH,
  RUST_STEAMBRIDGE_LAUNCH,
  RUST_STEAMBRIDGE_OTHER_SESSION,
  RUST_STEAMBRIDGE_PLACE_SHIM,
  RUST_STEAMBRIDGE_PLAY_HERE,
  RUST_STEAMBRIDGE_REDIST_INSTALL,
  RUST_STEAMBRIDGE_REMOVE_ALL_COPIES,
  RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE,
  RUST_STEAMBRIDGE_SESSION_PHASE,
  RUST_STEAMBRIDGE_SESSION_STOP,
  RUST_STEAMBRIDGE_UNINSTALL,
  RUST_STEAMBRIDGE_UPDATE,
  RUST_STEAMBRIDGE_VERIFY,
  RUST_STEAMLIB_APPLY_ENRICHMENT,
  RUST_STEAMLIB_BRIDGE_FAILED,
  RUST_STEAMLIB_BRIDGE_RUNNING,
  RUST_STEAMLIB_CHANNELS,
  RUST_STEAMLIB_INSTALL_CLEAR,
  RUST_STEAMLIB_INSTALL_SET,
  RUST_STEAMLIB_MAC_ARCH,
  RUST_STEAMLIB_RECONCILE,
  RUST_STEAMLIB_SESSION_NATIVE,
  RUST_STEAMLIB_SNAPSHOT,
  RUST_STEAMLIB_UNINSTALL_OBSERVE,
  RUST_STEAMINSTALL_CHANNELS,
  RUST_STEAMINSTALL_CANCEL,
  RUST_STEAMINSTALL_DELETE_CANCELLED,
  RUST_STEAMINSTALL_DETECT_UPDATES,
  RUST_STEAMINSTALL_HANDOFF,
  RUST_STEAMINSTALL_HELPER_REQUEST,
  RUST_STEAMINSTALL_INSTALL,
  RUST_STEAMINSTALL_LIBRARY_TARGETS,
  RUST_STEAMINSTALL_PRESCREEN,
  RUST_STEAMINSTALL_QUEUE_HEAD_INSTALLED,
  RUST_STEAMINSTALL_READ_ACF_INSTALLDIR,
  RUST_STEAMINSTALL_RESUME,
  RUST_STEAMINSTALL_SELECT_FILES,
  RUST_STEAMINSTALL_UNINSTALL_NATIVE,
  RUST_STEAMINSTALL_UPDATE_NATIVE,
  RUST_STEAMINSTALL_UPDATE_PROMPT_ANSWER,
  RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN,
  RUST_STEAMINSTALL_VALIDATE,
  RUST_STEAMLAUNCH_CHANNELS,
  RUST_STEAMLAUNCH_DIRECT_LAUNCH_VERDICT,
  RUST_STEAMLAUNCH_ENRICH,
  RUST_STEAMLAUNCH_INSTALL,
  RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE,
  RUST_STEAMLAUNCH_PLAY,
  RUST_STEAMLAUNCH_ROUTE,
  RUST_STEAMLAUNCH_STOP,
  RUST_STEAMLAUNCH_UNINSTALL,
  RUST_STEAMLAUNCH_UPDATE,
  RUST_STEAMSVC_CHANNELS,
  RUST_STEAMSVC_NOTE_AUTH_TRIGGER,
  RUST_STEAMSVC_NOTE_REFRESH_TRIGGER,
  RUST_STEAMSVC_PROBE_CREDENTIAL,
  RUST_STEAMSVC_REFRESH,
  RUST_STEAMSVC_SESSION_ACQUIRE,
  RUST_STEAMSVC_SESSION_ACQUIRE_OPEN,
  RUST_WINDOWS_SHELL_FOLDER_READ
} from 'common/types/sidecarTransport'

const fixture = (name: string): Record<string, unknown> =>
  JSON.parse(
    readFileSync(join(__dirname, '../../../../meta/fixtures', name), 'utf8')
  )

// 96.1-06: the facts a bottle stop carries when the TS has nothing to protect and no engine to name.
const BOTTLE_FACTS = {
  protectedNames: [],
  drmRunnerBinDir: null,
  registeredWineserverBin: null,
  hintWineBins: []
}

describe('rustInvokeArgs', () => {
  it('has exactly one schema per RUST_INVOKE_CHANNELS entry', () => {
    expect(Object.keys(rustInvokeArgs).sort()).toEqual(
      [...RUST_INVOKE_CHANNELS].sort()
    )
    // Quick 261120-pp4: 118 -> 117, the picker-window open channel deleted with the custom invite picker.
    // Phase 82 plan 05: 117 -> 119, the two safety_* channels.
    // Debug bridged-launch-steam-signed-out: 119 -> 120, steamfiles_read_loginusers_offline_mode.
    // Phase 85 plan 18: 120 -> 122, store_version_gate and store_backup_file.
    // Phase 85 plan 16: 122 -> 123, store_read_only_notice.
    // Phase 86 plan 08: 123 -> 125, info_recent_add and info_recent_remove.
    // Phase 86 plan 10: 125 -> 129, the four info_overrides_* ops.
    // Phase 86 plan 12: 129 -> 132, the three info_anticheat_* ops.
    // Phase 86 plan 18: 132 -> 133, info_gog_discounts.
    // Phase 86 plan 19: 133 -> 134, info_crossover_rating_map.
    // Phase 86 plan 20: 134 -> 135, info_umu_get.
    // Phase 86 plan 22: 135 -> 137, info_wiki_get and info_wiki_cache_clear.
    // Phase 87 plan 18: 137 -> 139, wine_runtime_is_installed and wine_runtime_download.
    // Phase 87 plan 20: 139 -> 143, wine_manager_refresh, wine_manager_install, wine_manager_list and
    // wine_releases_info_ready.
    // Phase 87 plan 24: 143 -> 145, wine_valid and wine_run_command.
    // Phase 87 plan 26: 145 -> 147, wine_discover_alternatives and wine_discover_crossover.
    // Phase 87 plan 31: 147 -> 148, engine_set_online.
    // Phase 87 plan 34: 148 -> 149, wine_dxvk_install_remove.
    // Phase 87 plan 35: 149 -> 154, wine_winetricks_apply, _available, _installed, _install and _list_installed.
    // Phase 87 plan 36: 154 -> 156, wine_run_command_for_game and wine_tool_call.
    // Phase 87 plan 42: 156 -> 167, the eleven bottle, ledger and selection ops.
    // Phase 87 plan 52: 167 -> 172, engine_launch_select, _arm_deadline, _end, _settings_get and engine_state_get.
    // Phase 87 plan 53: 172 -> 173, engine_dialog_displayed.
    // Phase 87 plan 54: 173 -> 183, engine_decide_launch, _decide_creation, _preflight_crossover, _is_crossover_missing,
    // engine_cx_resolve_bin_dir, the three engine_state_* writes and engine_deadline_arm and _cancel.
    // Phase 87 plan 55: 183 -> 185, engine_run_tool and engine_cancel.
    // Phase 87 plan 56a: 185 -> 188, engine_resolve_tool_settings, engine_non_crossover_engine and engine_fallback_ensure.
    // Phase 87 plan 70: 188 -> 189, engine_bottle_remove_per_game.
    // Phase 88 plan 12: 189 -> 191, knownfix_launch_overrides and knownfix_fetch_remote.
    // Phase 88 plan 13: 191 -> 193, knownfix_apply_profile_registry and knownfix_profile_overlay_env.
    // Phase 88 plan 14: 193 -> 195, knownfix_apply_registry and knownfix_resolve_overlay_env.
    // Phase 88 plan 15: 195 -> 196, knownfix_report_detected.
    // Phase 94 plan 11: 189 -> 190, shortcuts_exist.
    // Phase 94 plan 22: 190 -> 195, shortcuts_add, shortcuts_remove and the three shortcuts_steam_* ops.
    // Debug humble-library-cloudflare-403: 202 -> 205, humble_action_open, _post and _close.
    // Phase 88.1 plan 07: 205 -> 210, launch_setup_wrapper_env_vars, launch_setup_env_vars, launch_setup_wine_env_vars,
    // launch_setup_wrappers and launch_known_fix_env.
    // Phase 88.1 plan 08: 210 -> 211, launch_verify_wine_prefix.
    // Phase 88.1 plan 11: 211 -> 213, launch_epic_service_offline and launch_prepare.
    // Phase 88.1 plan 12: 213 -> 214, launch_prepare_wine_begin.
    // Phase 88.1 plan 13: 214 -> 215, launch_prepare_wine_finish.
    // Phase 88.1 plan 14: 215 -> 216, launch_check_wine_before_launch.
    // Phase 88.1 plan 19: 216 -> 207, the nine channels no TS caller reaches any more (wine_runtime_is_installed,
    // wine_runtime_download, wine_manager_install, wine_manager_list, wine_winetricks_list_installed,
    // engine_launch_arm_deadline, knownfix_apply_profile_registry, knownfix_profile_overlay_env and wine_manager_refresh).
    // Phase 88.2 plan 15: 207 -> 210, launch_runner_call, launch_runner_kill and launch_runner_abort.
    // Phase 88.2 plan 17: 210 -> 213, launch_wine_command, launch_wine_path and launch_script_run.
    // Phase 88.2 plan 17 task 2: 213 -> 217, launch_spawn_async, launch_tracked_kill, launch_tracked_kill_all and launch_games_running.
    // Phase 88.2 plan 20: 217 -> 218, launch_ask_force_uninstall.
    // Phase 88.3 plan 06: 218 -> 219, launch_run.
    // Phase 88.3 plan 11: 219 -> 222, launch_flight_begin, launch_flight_wait and launch_flight_end.
    // Phase 88.3 plan 12: 222 -> 223, launch_readopted_announce.
    // Phase 88.3 plan 13: 223 -> 224, launch_window_raise.
    // Phase 88.3 plan 19: 224 -> 223, launch_script_run, which no TS caller reaches any more (the Rust funnel runs the launch scripts).
    // Phase 89 plan 12: 223 -> 240, the seventeen steamlib_* owner channels (the sixteen of the plan and
    // steamlib_update_needs_pics, which 89-10 added for 89-19's batched PICS shim).
    // Phase 89 plan 18: 240 -> 239, steampoll_native_in_flight (the owner holds the flag, read through the sink).
    // Quick 261128-7wv: 239 -> 240, windows_shell_folder_read.
    // Phase 90 plan 14: 240 -> 247, the seven steamsvc_* channels.
    // Phase 90 plan 19: 247 -> 226, the twenty steamcm_* channels and steamlib_apply_refresh that carried session policy or a
    // token (P-11).
    // Phase 90.1 plan 19 (2026-12-04): 226 -> 227, steaminstall_install.
    // Phase 90.1 plan 19 task 2 (2026-12-04): 227 -> 249, the other twenty-two steaminstall_* ops.
    // Phase 90.1 plan 27 (2026-12-04): 249 -> 245, the four depot job channels (depot_job_run, depot_job_cancel, depot_finalize,
    // depot_manifest_summary): gamelib-steaminstall runs depot jobs in process (SC2).
    // Phase 90.2 plan 07 (2026-12-05): 245 -> 246, steamlib_bridge_running (ruling 5).
    // Phase 90.2 plan 20 (2026-12-05): 246 -> 247, steamlaunch_play.
    // Phase 90.2 plan 20 task 2 (2026-12-05): 247 -> 255, the other eight steamlaunch_* ops.
    // Phase 90.2 plan 26 (2026-12-05): 255 -> 254, steamlib_update_set_estimate (the 90.1 deferred sweep).
    // Phase 90.2 plan 26 task 2 (2026-12-05): 254 -> 250, steamlib_resume, steamlib_update_needs_pics, steamlib_update_observe
    // and steamsvc_ensure_client_ready (the rest of the 90.1 deferred sweep).
    // Quick 261204-l6w (merged in 90.2-28): 250 -> 251, launch_games_list.
    // a4348dad2 (bridge reap, 2026-12-06): 251 -> 252, engine_bottle_reap_survivors; the count was not bumped there, so the
    // 90.2-38 clean-worktree proof caught it.
    // Phase 94 plan 29 (2026-12-07): 252 -> 255, humble_sign_in_probe, humble_is_logged_in and humble_recompute_ownership (the
    // sidecar's three remaining Humble calls, D-24).
    // Phase 94 plan 32 (D-26, 2026-12-07): 255 -> 254, humble_reveal_post, deleted after the live gate reveal-posted through humble_action_post.
    // Phase 91 plan 19 (merged 2026-12-08): 254 -> 256, legendary_install and legendary_update.
    // Phase 95 plan 01 (2026-12-08): 256 -> 257, steambridge_resolve_launch_exe.
    // Phase 95 plan 10 (2026-12-08): 257 -> 258, steambridge_place_shim.
    // 95-21 (2026-12-08): 258 -> 257, steamlib_bridge_uninstalled retired with its uncalled shim (95-20); the crate op stays for the 95.3 Rust bridge uninstall.
    // 95.1-07 (2026-12-09): 257 -> 258, steambridge_redist_install.
    // 95.1-14 (2026-12-09): 258 -> 259, engine_bottle_remove_bridge.
    // 95.1-20 (2026-12-09): 259 -> 258, steaminstall_shared_redist retired (the bridge runner downloads in process).
    // 95.1-21 (2026-12-09): 258 -> 256, store_version_gate and store_backup_file retired (Q3; the Rust ledger asks gamelib_store in process).
    // 95.2-06 (2026-12-09): 256 -> 258, steambridge_install and steambridge_install_finish.
    // 95.2-16 (2026-12-09): 258 -> 257, steamlib_bridge_installed retired with its uncalled shim; the crate op stays, the bridge install op's `OwnerInstallLibrary` calls the owner's `bridge_installed` in process.
    // 95.3-07 (2026-12-09): 257 -> 258, steambridge_uninstall.
    // 95.3-10 (2026-12-10): 258 -> 260, steambridge_update and steambridge_verify.
    // 95.3-20 (2026-12-10): 260 -> 254, six channels retired: steaminstall_bridge_update_context, steaminstall_estimate_update, steaminstall_download_depots, steaminstall_verify and steaminstall_read_acf_installed_depots (the bridge crate calls their library functions in process) and steamlib_update_invalidate (the update's finish forgets the state in process through `MaintenanceLibrary`).
    // 96-13 (2026-12-10): 254 -> 256, steambridge_helper_hosting and steambridge_helper_stop.
    // 96-15 (2026-12-10): 256 -> 259, steambridge_helper_ensure, steambridge_other_session and steambridge_play_here.
    // 96.1-06 (2026-12-10): 259 -> 261, steambridge_bottle_stop and steambridge_bottle_settle.
    // 96.1-07 (2026-12-10): 261 -> 264, steambridge_bottle_provision, steambridge_bottle_provision_cancel and steambridge_bottle_discard.
    // 96.1-09 (2026-12-10): 264 -> 259, the five bridge-only engine bottle channels retired (their engine ops stay for the in-process BridgeEngine).
    // 96.2-11 (2026-12-11): 259 -> 262, steambridge_launch, steambridge_session_stop and steambridge_session_phase.
    // 96.2-21 (2026-12-11): 262 -> 260, engine_deadline_arm and engine_deadline_cancel retired with the TS bridge deadline (SC2).
    // Phase 91.1 plan 12 (2026-12-08): 256 -> 260, legendary_logout, legendary_login, legendary_probe and legendary_is_logged_in.
    // Phase 91.1 plan 17 (2026-12-09): 260 -> 261, legendary_library_snapshot (the Epic mirror's boot pull).
    // Phase 91.1 plan 23 (2026-12-09): 261 -> 262, legendary_games_list (the tracer of the generic legendary ops).
    // Phase 91.1 plan 23, read ops: 262 -> 270, library_init, refresh, refresh_installed, game_info, get_install_info, list_updateable,
    // launch_options and extra_info.
    // Phase 91.1 plan 23, write ops: 270 -> 272, apply_mac_arch and force_uninstall.
    // Phase 91.1 plan 23, long ops: 272 -> 278, repair, uninstall, move_install, import, sync_saves and change_install_path.
    // Phase 91.2 plan 09 (2026-12-10): 278 -> 279, legendary_default_save_path (the save-sync dialog's Epic default path).
    // Phase 91.2 plan 10 (2026-12-10): 279 -> 281, legendary_clear_cache and legendary_cleanup (the Epic cache clear and `legendary cleanup`).
    // 96.3-12 (2026-12-12): 285 -> 286, steambridge_remove_all_copies.
    // Merge of main into phase/95 (2026-12-11): 256 + 4 (Phase 95-96.2) + 25 (Phase 91.1-91.2) = 285.
    expect(RUST_INVOKE_CHANNELS).toHaveLength(286)
  })

  it('parses the store-embed wire fixtures', () => {
    const wire = fixture('store-embed-wire-args.json')
    for (const channel of [
      'store_embed_open',
      'store_embed_set_bounds',
      'store_embed_navigate'
    ] as const) {
      expect(rustInvokeArgs[channel].safeParse(wire[channel]).success).toBe(
        true
      )
    }
  })

  it('parses every tray_set_icon wire fixture', () => {
    const wire = fixture('tray-set-icon-wire-args.json')
      .tray_set_icon as Record<string, unknown>
    for (const payload of Object.values(wire)) {
      expect(rustInvokeArgs.tray_set_icon.safeParse(payload).success).toBe(true)
    }
  })

  it('accepts the Humble server-action session args and rejects drift (debug humble-library-cloudflare-403)', () => {
    const open = rustInvokeArgs[RUST_HUMBLE_ACTION_OPEN]
    const page = { pageUrl: 'https://www.humblebundle.com/home/library' }
    expect(open.safeParse([page]).success).toBe(true)
    expect(
      open.safeParse([{ ...page, userAgent: 'Mozilla/5.0' }]).success
    ).toBe(true)
    expect(open.safeParse([{ ...page, userAgent: null }]).success).toBe(true)
    for (const bad of [
      [],
      [{}],
      [{ pageUrl: 7 }],
      [{ ...page, userAgent: 7 }],
      [{ ...page, extra: 1 }]
    ]) {
      expect(open.safeParse(bad).success).toBe(false)
    }

    const post = rustInvokeArgs[RUST_HUMBLE_ACTION_POST]
    const pair = (name: string, value: string) => ({ name, value })
    const multipart = {
      sessionId: 'loginwin-1',
      path: '/home/library?page=2',
      headers: [
        pair('Accept', 'text/x-component'),
        pair('Next-Action', '40ab')
      ],
      bodyKind: 'multipart',
      parts: [pair('_1_page', '2'), pair('0', '[{},"$K1"]')],
      referrer: '/home/library?page=2',
      redirect: 'follow'
    }
    const text = {
      sessionId: 'loginwin-1',
      path: '/home/library/abc',
      headers: [pair('Content-Type', 'text/plain;charset=UTF-8')],
      bodyKind: 'text',
      text: '["k","i","$undefined"]'
    }
    expect(post.safeParse([multipart]).success).toBe(true)
    expect(post.safeParse([text]).success).toBe(true)
    // Order is part of the contract: the root part `0` the caller put last stays last.
    const parsed = post.safeParse([multipart])
    expect(parsed.success && parsed.data[0].parts?.map((p) => p.name)).toEqual([
      '_1_page',
      '0'
    ])
    for (const bad of [
      [],
      [{ ...text, bodyKind: 'json' }],
      [{ ...text, redirect: 'error' }],
      [{ ...text, headers: [{ name: 'Accept' }] }],
      [{ ...text, headers: 'Accept: x' }],
      [{ ...text, parts: [{ name: 'a', value: 1 }] }],
      [{ ...text, extra: 1 }],
      [{ ...text, sessionId: undefined }]
    ]) {
      expect(post.safeParse(bad).success).toBe(false)
    }

    const close = rustInvokeArgs[RUST_HUMBLE_ACTION_CLOSE]
    expect(close.safeParse([{ sessionId: 'loginwin-1' }]).success).toBe(true)
    for (const bad of [
      [],
      [{}],
      [{ sessionId: 1 }],
      [{ sessionId: 'a', x: 1 }]
    ]) {
      expect(close.safeParse(bad).success).toBe(false)
    }
  })

  it('accepts the launch_flight_* keys, the wait join id and the end message and rejects drift (Phase 88.3 plan 11)', () => {
    const key = { runner: 'steam', appName: '480' }
    const begin = rustInvokeArgs[RUST_LAUNCH_FLIGHT_BEGIN]
    expect(begin.safeParse([key]).success).toBe(true)
    expect(
      begin.safeParse([{ runner: 'legendary', appName: 'alpha' }]).success
    ).toBe(true)
    for (const bad of [
      [],
      [{}],
      [{ runner: 'steam' }],
      [{ appName: '480' }],
      [{ ...key, runner: 7 }],
      [{ ...key, appName: 480 }],
      [{ ...key, extra: 1 }],
      ['steam:480'],
      [key, {}]
    ]) {
      expect(begin.safeParse(bad).success).toBe(false)
    }
    // The wait names the join a begin answered (88.3 WR-13), never a key.
    const wait = rustInvokeArgs[RUST_LAUNCH_FLIGHT_WAIT]
    const joinId = 'b'.repeat(32)
    expect(wait.safeParse([{ joinId }]).success).toBe(true)
    for (const bad of [
      [],
      [{}],
      [{ joinId: 7 }],
      [{ joinId, extra: 1 }],
      [key],
      [{ ...key, joinId }],
      [joinId],
      [{ joinId }, {}]
    ]) {
      expect(wait.safeParse(bad).success).toBe(false)
    }
    const end = rustInvokeArgs[RUST_LAUNCH_FLIGHT_END]
    const flightId = 'a'.repeat(32)
    for (const result of [true, false, null, 'done', { status: 'done' }, 3]) {
      expect(end.safeParse([{ flightId, result }]).success).toBe(true)
    }
    for (const bad of [
      [],
      [{}],
      [{ flightId }],
      [{ result: true }],
      [{ flightId: 7, result: true }],
      [{ flightId, result: true, extra: 1 }],
      [flightId],
      [{ flightId, result: true }, {}]
    ]) {
      expect(end.safeParse(bad).success).toBe(false)
    }
  })

  it('accepts only an empty argument list for launch_readopted_announce (Phase 88.3 plan 12)', () => {
    const announce = rustInvokeArgs[RUST_LAUNCH_READOPTED_ANNOUNCE]
    expect(announce.safeParse([]).success).toBe(true)
    for (const bad of [[{}], [null], ['x'], [1, 2], [[]]]) {
      expect(announce.safeParse(bad).success).toBe(false)
    }
  })

  it('accepts only an empty argument list for launch_games_list (quick 261204-l6w)', () => {
    const list = rustInvokeArgs[RUST_LAUNCH_GAMES_LIST]
    expect(list.safeParse([]).success).toBe(true)
    for (const bad of [[{}], [null], ['x'], [1, 2], [[]]]) {
      expect(list.safeParse(bad).success).toBe(false)
    }
  })

  it('accepts the launch_window_raise message and rejects drift (Phase 88.3 plan 13)', () => {
    const raise = rustInvokeArgs[RUST_LAUNCH_WINDOW_RAISE]
    for (const ok of [
      [{ context: 'bridge:1' }],
      [{ context: 'c', pids: [] }],
      [{ context: 'c', pids: ['1', 'x'], processNames: ['A.exe'] }]
    ]) {
      expect(raise.safeParse(ok).success).toBe(true)
    }
    for (const bad of [
      [],
      [{}],
      [{ pids: ['1'] }],
      [{ context: 1 }],
      [{ context: 'c', pids: 'x' }],
      [{ context: 'c', pids: [1] }],
      [{ context: 'c', processNames: [null] }],
      [{ context: 'c', script: 'x' }],
      [{ context: 'c' }, { context: 'c' }],
      ['c']
    ]) {
      expect(raise.safeParse(bad).success).toBe(false)
    }
  })

  it('accepts the launch_run Play message and rejects drift (Phase 88.3 plan 06)', () => {
    const run = rustInvokeArgs[RUST_LAUNCH_RUN]
    const play = { appName: 'alpha', runner: 'legendary' }
    expect(run.safeParse([play]).success).toBe(true)
    expect(
      run.safeParse([
        {
          ...play,
          launchArguments: { type: 'basic', name: 'Windowed' },
          skipVersionCheck: false,
          args: ['-windowed', '-nosplash']
        }
      ]).success
    ).toBe(true)
    for (const runner of ['gog', 'nile', 'sideload', 'steam']) {
      expect(run.safeParse([{ ...play, runner }]).success).toBe(true)
    }
    for (const bad of [
      [],
      [{}],
      [{ appName: 'alpha' }],
      [{ runner: 'legendary' }],
      [{ ...play, runner: 'epic' }],
      [{ ...play, appName: 7 }],
      [{ ...play, skipVersionCheck: 'yes' }],
      [{ ...play, args: '-windowed' }],
      [{ ...play, args: [1] }],
      [{ ...play, launchArguments: 'basic' }],
      [{ ...play, launchArguments: ['basic'] }],
      [{ ...play, extra: 1 }],
      [play, {}]
    ]) {
      expect(run.safeParse(bad).success).toBe(false)
    }
  })

  it('accepts the wiki lookup args and the empty clear arg, and rejects drift (Phase 86 plan 22)', () => {
    const get = rustInvokeArgs[RUST_INFO_WIKI_GET]
    const game = { title: 'Portal 2', appName: '620', runner: 'steam' }
    expect(get.safeParse([game]).success).toBe(true)
    expect(get.safeParse([{ ...game, forceRefresh: true }]).success).toBe(true)
    for (const bad of [
      [],
      [{ ...game, runner: 'epic' }],
      [{ ...game, forceRefresh: 'yes' }],
      [{ ...game, extra: 1 }],
      [{ title: 'Portal 2', appName: '620' }]
    ]) {
      expect(get.safeParse(bad).success).toBe(false)
    }
    const clear = rustInvokeArgs[RUST_INFO_WIKI_CACHE_CLEAR]
    expect(clear.safeParse([{}]).success).toBe(true)
    expect(clear.safeParse([]).success).toBe(false)
    expect(clear.safeParse([{ x: 1 }]).success).toBe(false)
  })

  it('accepts the shortcut exists args with or without a title, and rejects drift (Phase 94 plan 11)', () => {
    const exist = rustInvokeArgs[RUST_SHORTCUTS_EXIST]
    const game = { appName: '620', runner: 'steam' }
    expect(exist.safeParse([game]).success).toBe(true)
    expect(exist.safeParse([{ ...game, title: 'Portal 2' }]).success).toBe(true)
    for (const bad of [
      [],
      [{ ...game, runner: 'epic' }],
      [{ ...game, title: 7 }],
      [{ ...game, title: null }],
      [{ ...game, extra: 1 }],
      [{ runner: 'steam' }],
      [game, game]
    ]) {
      expect(exist.safeParse(bad).success).toBe(false)
    }
  })

  it('accepts only the two readable shell folders and rejects drift (quick 261128-7wv)', () => {
    const read = rustInvokeArgs[RUST_WINDOWS_SHELL_FOLDER_READ]
    expect(read.safeParse([{ name: 'Desktop' }]).success).toBe(true)
    expect(read.safeParse([{ name: 'Personal' }]).success).toBe(true)
    for (const bad of [
      [{ name: 'Startup' }],
      [{ name: 'Desktop', extra: 1 }],
      [{}],
      []
    ]) {
      expect(read.safeParse(bad).success).toBe(false)
    }
  })

  it('accepts the shortcut write args and rejects drift (Phase 94 plan 22)', () => {
    const game = {
      appName: 'g1',
      runner: 'gog',
      title: 'Game One',
      isDlc: false,
      canAddSteamShortcut: true
    }
    const settings = {
      addDesktopShortcuts: true,
      addStartMenuShortcuts: false,
      addSteamShortcuts: false
    }
    const full = {
      ...game,
      artSquare: 'a',
      artCover: 'c',
      artLogo: 'l',
      installPath: '/i',
      executable: 'e',
      gogExecutable: 'g',
      gogProductIcon: '//x'
    }
    const add = rustInvokeArgs[RUST_SHORTCUTS_ADD]
    expect(add.safeParse([{ game, settings, notify: true }]).success).toBe(true)
    expect(
      add.safeParse([
        {
          game: full,
          settings: { ...settings, defaultSteamPath: '/s' },
          fromMenu: false,
          notify: false
        }
      ]).success
    ).toBe(true)
    for (const bad of [
      [],
      [{ game, settings }],
      [{ game, notify: true }],
      [{ game: { ...game, extra: 1 }, settings, notify: true }],
      [{ game: { ...game, runner: 'epic' }, settings, notify: true }],
      [{ game: { ...game, isDlc: undefined }, settings, notify: true }],
      [{ game, settings: { ...settings, extra: 1 }, notify: true }],
      [{ game, settings, notify: true, fromMenu: null }]
    ]) {
      expect(add.safeParse(bad).success).toBe(false)
    }
    expect(
      rustInvokeArgs[RUST_SHORTCUTS_REMOVE].safeParse([{ game, notify: false }])
        .success
    ).toBe(true)
    expect(
      rustInvokeArgs[RUST_SHORTCUTS_REMOVE].safeParse([
        { game, settings, notify: false }
      ]).success
    ).toBe(false)
    for (const channel of [
      RUST_SHORTCUTS_STEAM_ADD,
      RUST_SHORTCUTS_STEAM_REMOVE,
      RUST_SHORTCUTS_STEAM_IS_ADDED
    ]) {
      const steam = rustInvokeArgs[channel]
      expect(steam.safeParse([{ game, settings }]).success).toBe(true)
      expect(steam.safeParse([{ game, settings, notify: true }]).success).toBe(
        false
      )
      expect(steam.safeParse([{ game }]).success).toBe(false)
    }
  })

  it('rejects a payload that omits a required field', () => {
    expect(
      rustInvokeArgs.store_embed_set_bounds.safeParse([{ x: 1 }]).success
    ).toBe(false)
  })

  it('accepts a safety request, keeps an unreadable known-installs null, and rejects drift', () => {
    const target = {
      id: 'a',
      path: '/g/a',
      kind: 'game-install',
      trustRoot: '/g'
    }
    const ok = [
      { targets: [target], knownInstalls: null, protectedRoots: ['/home'] }
    ]
    expect(rustInvokeArgs.safety_check_removal.safeParse(ok).success).toBe(true)
    expect(rustInvokeArgs.safety_remove_tree.safeParse(ok).success).toBe(true)
    const extra = [{ ...ok[0], bogus: 1 }]
    expect(rustInvokeArgs.safety_check_removal.safeParse(extra).success).toBe(
      false
    )
    const badKind = [{ ...ok[0], targets: [{ ...target, kind: 'elsewhere' }] }]
    expect(rustInvokeArgs.safety_check_removal.safeParse(badKind).success).toBe(
      false
    )
  })

  describe('the steamlib_* owner channels (Phase 89 plan 12)', () => {
    const roots = { steamRoot: '/steam', bottleSteamappsRoot: null }
    const game = {
      runner: 'steam',
      app_name: '730',
      title: 'Counter-Strike',
      art_cover: '',
      art_square: '',
      is_installed: false,
      install: {},
      canRunOffline: false
    }
    const app = { appId: '730' }
    // One accepted payload and one or more rejected ones per channel.
    const table: Record<string, { ok: unknown[]; bad: unknown[][] }> = {
      [RUST_STEAMLIB_APPLY_ENRICHMENT]: {
        ok: [{ ...app, game }],
        bad: [[{ ...app, game: { ...game, bogus: 1 } }], [{ ...app }]]
      },
      [RUST_STEAMLIB_BRIDGE_FAILED]: {
        ok: [{ ...app, op: 'mark' }],
        bad: [[{ ...app, op: 'toggle' }], [{ appId: 'x', op: 'mark' }]]
      },
      [RUST_STEAMLIB_BRIDGE_RUNNING]: {
        ok: [
          { ...app, op: 'set' },
          { ...app, op: 'clear' }
        ],
        bad: [
          [{ ...app, op: 'mark' }],
          [{ appId: 'x', op: 'set' }],
          [{ ...app }],
          [{ ...app, op: 'set', extra: 1 }]
        ]
      },
      [RUST_STEAMLIB_INSTALL_CLEAR]: {
        ok: [app],
        bad: [[{ appId: '' }], [{ ...app, extra: 1 }]]
      },
      [RUST_STEAMLIB_MAC_ARCH]: {
        ok: [
          { ...app, op: 'check', source: 'native' },
          { ...app, op: 'verdict', verdict: '64' },
          { ...app, op: 'seedKnownFix', saysMac32: true }
        ],
        bad: [[{ ...app, op: 'verdict', verdict: '16' }], [{ ...app, op: 'x' }]]
      },
      [RUST_STEAMLIB_RECONCILE]: {
        ok: [
          { roots, mode: 'boot', inFlight: [] },
          { roots, mode: 'afterRefresh', appIds: ['1'], inFlight: ['2'] },
          { roots, mode: 'focus', inFlight: [], bridgeAllowlist: ['730'] }
        ],
        bad: [
          [{ roots, mode: 'sometimes', inFlight: [] }],
          [{ roots, mode: 'boot' }],
          [{ roots, mode: 'boot', inFlight: ['not-a-number'] }],
          [{ roots, mode: 'boot', inFlight: Array(20001).fill('1') }]
        ]
      },
      [RUST_STEAMLIB_SESSION_NATIVE]: {
        ok: [{ ...app, token: 1, op: 'begin' }],
        bad: [
          [{ ...app, token: 0, op: 'begin' }],
          [{ ...app, token: 1.5, op: 'begin' }],
          [{ ...app, token: 1, op: 'finish' }]
        ]
      },
      [RUST_STEAMLIB_SNAPSHOT]: {
        ok: [{}],
        bad: [[{ extra: 1 }], [{}, {}]]
      },
      [RUST_STEAMLIB_UNINSTALL_OBSERVE]: {
        ok: [
          { ...app, source: 'bottle', roots },
          { ...app, source: 'native', roots, bridgeAuthoritative: true }
        ],
        bad: [
          [{ ...app, source: 'steam', roots }],
          [{ ...app, source: 'native' }]
        ]
      }
    }

    it('has a case for every channel but steamlib_install_set, which has its own', () => {
      expect(Object.keys(table).sort()).toEqual(
        RUST_STEAMLIB_CHANNELS.filter(
          (c) => c !== RUST_STEAMLIB_INSTALL_SET
        ).sort()
      )
    })

    it.each(Object.keys(table))(
      '%s accepts a valid call and rejects drift',
      (channel) => {
        const schema = rustInvokeArgs[channel as keyof typeof rustInvokeArgs]
        const { ok, bad } = defined(table[channel], channel)
        for (const payload of ok) {
          expect(schema.safeParse([payload]).success).toBe(true)
        }
        for (const args of bad) {
          expect(schema.safeParse(args).success).toBe(false)
        }
        // An empty argument list is never a valid call, except a snapshot's.
        expect(schema.safeParse([]).success).toBe(
          channel === RUST_STEAMLIB_SNAPSHOT
        )
      }
    )

    it('accepts a steamlib_install_set call and rejects drift', () => {
      const schema = rustInvokeArgs[RUST_STEAMLIB_INSTALL_SET]
      const ok = {
        appId: '730',
        installPath: '/games/steamapps/common/Counter-Strike',
        sizeOnDisk: '1048576',
        source: 'native'
      }
      expect(schema.safeParse([ok]).success).toBe(true)
      expect(schema.safeParse([{ ...ok, buildid: '9000' }]).success).toBe(true)
      for (const bad of [
        [],
        [{}],
        [{ ...ok, extra: 1 }],
        [{ ...ok, appId: '' }],
        [{ ...ok, appId: '12345678901' }],
        [{ ...ok, appId: '73a' }],
        [{ ...ok, installPath: 'x'.repeat(65537) }],
        [{ ...ok, sizeOnDisk: '9'.repeat(257) }],
        [{ ...ok, buildid: 'b'.repeat(257) }],
        [{ ...ok, source: 'steam' }]
      ]) {
        expect(schema.safeParse(bad).success).toBe(false)
      }
    })
  })

  describe('steam services (Phase 90)', () => {
    it('lists its channels in RUST_INVOKE_CHANNELS', () => {
      for (const channel of RUST_STEAMSVC_CHANNELS) {
        expect(RUST_INVOKE_CHANNELS).toContain(channel)
      }
    })

    it('has exactly six channels, none of which takes a token', () => {
      // 90.2-26 (2026-12-05): 7 -> 6, steamsvc_ensure_client_ready retired with its uncalled shim.
      expect(RUST_STEAMSVC_CHANNELS).toHaveLength(6)
      for (const channel of RUST_STEAMSVC_CHANNELS) {
        const schema = JSON.stringify(
          z.toJSONSchema(rustInvokeArgs[channel], { io: 'input' })
        )
        expect(schema).not.toMatch(/refresh_?token/i)
      }
    })

    it('steamsvc_session_acquire takes a reason and an optional app name', () => {
      const schema = rustInvokeArgs[RUST_STEAMSVC_SESSION_ACQUIRE]
      expect(schema.safeParse([{ reason: 'user-install' }]).success).toBe(true)
      expect(
        schema.safeParse([{ reason: 'login', appName: 'Half-Life' }]).success
      ).toBe(true)
      for (const bad of [
        [],
        [{}],
        [{ reason: 'boot-probe' }],
        [{ reason: 'login', extra: 1 }],
        [{ reason: 'login', refreshToken: 'x' }],
        [{ reason: 'login', appName: 'a'.repeat(257) }]
      ]) {
        expect(schema.safeParse(bad).success).toBe(false)
      }
    })

    it('steamsvc_session_acquire_open takes a reason only', () => {
      const schema = rustInvokeArgs[RUST_STEAMSVC_SESSION_ACQUIRE_OPEN]
      expect(schema.safeParse([{ reason: 'prescreen' }]).success).toBe(true)
      for (const bad of [
        [],
        [{ reason: 'prescreen', appName: 'x' }],
        [{ reason: 'nope' }]
      ]) {
        expect(schema.safeParse(bad).success).toBe(false)
      }
    })

    it('steamsvc_note_auth_trigger refuses boot-probe, which only the probe op notes', () => {
      const schema = rustInvokeArgs[RUST_STEAMSVC_NOTE_AUTH_TRIGGER]
      for (const trigger of [
        'startup',
        'user-refresh',
        'game-page',
        'user-install',
        'user-play',
        'login'
      ]) {
        expect(schema.safeParse([{ trigger }]).success).toBe(true)
      }
      for (const bad of [
        [{ trigger: 'boot-probe' }],
        [{ trigger: 'login', extra: 1 }],
        [{}],
        []
      ]) {
        expect(schema.safeParse(bad).success).toBe(false)
      }
    })

    it('steamsvc_note_refresh_trigger takes two bounded nullable strings', () => {
      const schema = rustInvokeArgs[RUST_STEAMSVC_NOTE_REFRESH_TRIGGER]
      expect(
        schema.safeParse([{ runner: null, origin: 'steam-login' }]).success
      ).toBe(true)
      expect(
        schema.safeParse([{ runner: 'steam', origin: null }]).success
      ).toBe(true)
      for (const bad of [
        [{ runner: 'steam' }],
        [{ runner: 'steam', origin: 'x'.repeat(65) }],
        [{ runner: 'steam', origin: null, extra: 1 }]
      ]) {
        expect(schema.safeParse(bad).success).toBe(false)
      }
    })

    it('steamsvc_refresh takes the roots and the in-flight installs, bounded', () => {
      const schema = rustInvokeArgs[RUST_STEAMSVC_REFRESH]
      const roots = { steamRoot: '/steam' }
      expect(schema.safeParse([{ roots }]).success).toBe(true)
      expect(
        schema.safeParse([
          {
            roots: {
              ...roots,
              bottleSteamappsRoot: null,
              bridgeBottles: [{ name: 'b', steamappsDir: '/b/steamapps' }],
              bridgeRootByApp: { '10': '/b/steamapps', '20': null }
            },
            inFlight: ['10', '20']
          }
        ]).success
      ).toBe(true)
      for (const bad of [
        [],
        [{}],
        [{ roots: {} }],
        [{ roots: { ...roots, extra: 1 } }],
        [{ roots, inFlight: ['1a'] }],
        [{ roots, extra: 1 }],
        [{ roots: { steamRoot: 'x'.repeat(65537) } }],
        [
          {
            roots: {
              ...roots,
              bridgeBottles: Array(257).fill({ name: 'b', steamappsDir: '/b' })
            }
          }
        ]
      ]) {
        expect(schema.safeParse(bad).success).toBe(false)
      }
    })

    it('steamsvc_probe_credential takes no arguments', () => {
      const schema = rustInvokeArgs[RUST_STEAMSVC_PROBE_CREDENTIAL]
      expect(schema.safeParse([]).success).toBe(true)
      for (const bad of [[{}], ['x'], [null]]) {
        expect(schema.safeParse(bad).success).toBe(false)
      }
    })
  })

  describe('steam install ops (Phase 90.1 plan 19)', () => {
    const inputSchema = (
      channel: (typeof RUST_STEAMINSTALL_CHANNELS)[number]
    ) =>
      JSON.stringify(z.toJSONSchema(rustInvokeArgs[channel], { io: 'input' }))

    it('lists its channels in RUST_INVOKE_CHANNELS, sorted', () => {
      for (const channel of RUST_STEAMINSTALL_CHANNELS) {
        expect(RUST_INVOKE_CHANNELS).toContain(channel)
      }
      expect([...RUST_STEAMINSTALL_CHANNELS]).toEqual(
        [...RUST_STEAMINSTALL_CHANNELS].sort()
      )
    })

    it('no channel names a token, a key or a request code', () => {
      for (const channel of RUST_STEAMINSTALL_CHANNELS) {
        expect(inputSchema(channel)).not.toMatch(
          /token|depotKey|requestCode|cdnUrl|password/i
        )
      }
    })

    it('steaminstall_install takes the app, the OS and the optional target, source and install args', () => {
      const schema = rustInvokeArgs[RUST_STEAMINSTALL_INSTALL]
      expect(schema.safeParse([{ appId: '70', os: 'macos' }]).success).toBe(
        true
      )
      expect(
        schema.safeParse([
          {
            appId: '70',
            os: 'windows',
            targetSteamappsDirOverride: '/b/steamapps',
            pollerSource: 'bridge',
            installArgs: { path: '/lib', steamOptInDlc: ['71'] }
          }
        ]).success
      ).toBe(true)
      for (const ok of [null, undefined]) {
        expect(
          schema.safeParse([{ appId: '70', os: 'macos', pollerSource: ok }])
            .success
        ).toBe(true)
      }
      for (const bad of [
        [],
        [{}],
        [{ appId: '70' }],
        [{ appId: '70', os: 'amiga' }],
        [{ appId: '70', os: 'macos', extra: 1 }],
        [{ appId: '7'.repeat(65), os: 'macos' }],
        [{ appId: '70', os: 'macos', pollerSource: 'native' }],
        // 96.3-17 (D-04, PD-05): no TS channel names the bottled install.
        [{ appId: '70', os: 'macos', pollerSource: 'bottle' }],
        [
          {
            appId: '70',
            os: 'macos',
            targetSteamappsDirOverride: 'x'.repeat(65537)
          }
        ]
      ]) {
        expect(schema.safeParse(bad).success).toBe(false)
      }
    })

    it('counts a bound in UTF-16 units, as the crate does', () => {
      const schema = rustInvokeArgs[RUST_STEAMINSTALL_INSTALL]
      // 32 astral characters are 64 UTF-16 units: at the appId bound. One more unit is over it.
      const atBound = '\u{1F600}'.repeat(32)
      expect(schema.safeParse([{ appId: atBound, os: 'macos' }]).success).toBe(
        true
      )
      expect(
        schema.safeParse([{ appId: `${atBound}x`, os: 'macos' }]).success
      ).toBe(false)
    })

    // 95.1-20: 23 -> 22, steaminstall_shared_redist retired. 95.3-20: 22 -> 17, the five update and verify channels retired.
    it('has seventeen channels', () => {
      expect(RUST_STEAMINSTALL_CHANNELS).toHaveLength(17)
    })

    const opts = {
      os: 'windows',
      targetSteamappsDir: '/b/steamapps',
      installdir: 'Game'
    }
    const app = { appId: '70' }
    // One valid payload and the drift each channel refuses.
    const CASES: [
      (typeof RUST_STEAMINSTALL_CHANNELS)[number],
      unknown[],
      unknown[][]
    ][] = [
      [RUST_STEAMINSTALL_CANCEL, [app], [[{ appId: 70 }], [{ ...app, x: 1 }]]],
      [
        RUST_STEAMINSTALL_DELETE_CANCELLED,
        [
          {
            ...app,
            knownInstalls: [{ key: 'gog:1', path: '/g', title: 'G' }],
            protectedRoots: ['/p']
          }
        ],
        [
          [{ ...app, knownInstalls: [{ key: 'gog:1' }] }],
          [{ ...app, knownInstalls: [{ key: 'k', path: '/g', x: 1 }] }],
          [{ ...app, protectedRoots: ['x'.repeat(65537)] }]
        ]
      ],
      [
        RUST_STEAMINSTALL_DETECT_UPDATES,
        [{ appIds: ['70'], force: true, timeoutMs: 3000 }],
        [[{ timeoutMs: -1 }], [{ force: 'yes' }], [{ x: 1 }]]
      ],
      [
        RUST_STEAMINSTALL_HANDOFF,
        [{ ...app, experimentalInstallApp: true, path: '/lib' }],
        [[{ ...app, experimentalInstallApp: 'yes' }], [{ ...app, x: 1 }]]
      ],
      [
        RUST_STEAMINSTALL_HELPER_REQUEST,
        [
          {
            kind: 'move',
            ...app,
            libraryPath: '/l',
            wait: true,
            addLibrary: false
          }
        ],
        [[{ kind: 'uninstall', ...app }], [{ kind: 'install', ...app, x: 1 }]]
      ],
      [RUST_STEAMINSTALL_LIBRARY_TARGETS, [], [[{}]]],
      [
        RUST_STEAMINSTALL_PRESCREEN,
        [{ ...app, opts }],
        [[{ ...app, opts: { os: 'windows' } }]]
      ],
      [
        RUST_STEAMINSTALL_QUEUE_HEAD_INSTALLED,
        [{ ...app, params: { path: '/x', platformToInstall: 'Mac' } }],
        [[{ ...app, x: 1 }]]
      ],
      [
        RUST_STEAMINSTALL_READ_ACF_INSTALLDIR,
        [{ steamappsDir: '/s/steamapps', ...app }],
        [[{ ...app }], [{ steamappsDir: '/s', ...app, x: 1 }]]
      ],
      [RUST_STEAMINSTALL_RESUME, [app], [[{}]]],
      [
        RUST_STEAMINSTALL_SELECT_FILES,
        [{ ...app, opts, selectPaths: ['bin\\steam_api64.dll'] }],
        [[{ ...app, opts }], [{ ...app, opts, selectPaths: [1] }]]
      ],
      [
        RUST_STEAMINSTALL_UNINSTALL_NATIVE,
        [
          {
            ...app,
            mode: 'gamelib',
            roots: {
              steamRoot: '/s',
              bottleSteamappsRoot: null,
              bridgeSteamappsRoot: '/b'
            },
            bridgeAuthoritative: false,
            knownInstalls: null,
            protectedRoots: []
          }
        ],
        [
          [{ ...app, mode: 'nuke', roots: { steamRoot: '/s' } }],
          [{ ...app, mode: 'direct', roots: { steamRoot: '/s', x: 1 } }],
          [{ ...app, mode: 'direct' }]
        ]
      ],
      [
        RUST_STEAMINSTALL_UPDATE_NATIVE,
        [{ ...app, experimentalInstallApp: false }],
        [[{ ...app, x: 1 }]]
      ],
      [
        RUST_STEAMINSTALL_UPDATE_PROMPT_ANSWER,
        [{ ...app, targetBuild: '12', answer: 'dont-ask-again' }],
        [[{ ...app, targetBuild: '12', answer: 'later' }]]
      ],
      [
        RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN,
        [{ ...app, inFlight: false, queuedUpdate: true, queueRunning: false }],
        [[{ ...app, inFlight: false }]]
      ],
      [RUST_STEAMINSTALL_VALIDATE, [app], [[{ ...app, wait: true }]]]
    ]

    it.each(CASES.map(([channel, ok, bad]) => [channel, ok, bad] as const))(
      '%s accepts its payload and refuses drift',
      (channel, ok, bad) => {
        const schema = rustInvokeArgs[channel]
        expect(schema.safeParse(ok).success).toBe(true)
        for (const payload of bad) {
          expect(schema.safeParse(payload).success).toBe(false)
        }
      }
    )

    it('has a case for every channel but steaminstall_install, which has its own', () => {
      expect(
        [...CASES.map(([channel]) => channel), RUST_STEAMINSTALL_INSTALL].sort()
      ).toEqual([...RUST_STEAMINSTALL_CHANNELS])
    })

    it('marks every path member x-secret, so the generated Args redact it', () => {
      const schema = inputSchema(RUST_STEAMINSTALL_INSTALL)
      const json = JSON.parse(schema) as {
        prefixItems: [{ properties: Record<string, Record<string, unknown>> }]
      }
      const props = json.prefixItems[0].properties
      expect(props.targetSteamappsDirOverride?.['x-secret']).toBe(true)
      expect(props.installArgs?.['x-secret']).toBe(true)
    })
  })

  describe('steam launch ops (Phase 90.2 plan 20)', () => {
    const FLIGHT = '0123456789abcdef0123456789abcdef'
    const APP_BAD: unknown[][] = [
      [],
      [{}],
      [{ appId: 70 }],
      [{ appId: '7x' }],
      [{ appId: '4294967296' }],
      [{ appId: '70', extra: true }]
    ]
    // Each channel: payloads it accepts, then payloads it refuses (a wrong type, an unknown member, an appId that is not
    // a u32 in digits, a missing member). The crate re-decodes every one strictly (T-90.2-44).
    const CASES: [
      (typeof RUST_STEAMLAUNCH_CHANNELS)[number],
      unknown[][],
      unknown[][]
    ][] = [
      [
        RUST_STEAMLAUNCH_PLAY,
        [[{ appId: '70' }], [{ appId: '4294967295', flightId: FLIGHT }]],
        [
          [],
          [{}],
          [{ appId: 70 }],
          [{ appId: '7x' }],
          [{ appId: '4294967296' }],
          [{ appId: '12345678901' }],
          [{ appId: '70', flightId: 'ABC' }],
          [{ appId: '70', flightId: 7 }],
          [{ appId: '70', extra: true }],
          [{ appId: '70' }, {}]
        ]
      ],
      ...[
        RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE,
        RUST_STEAMLAUNCH_DIRECT_LAUNCH_VERDICT,
        RUST_STEAMLAUNCH_ENRICH
      ].map(
        (channel) =>
          [channel, [[{ appId: '70' }]], APP_BAD] as (typeof CASES)[number]
      ),
      [
        RUST_STEAMLAUNCH_STOP,
        [
          [{ appId: '70', phase: 'before-bridge' }],
          [{ appId: '70', phase: 'after-bridge' }]
        ],
        [
          [{ appId: '70' }],
          [{ appId: '70', phase: 'during' }],
          [{ appId: 70, phase: 'before-bridge' }],
          [{ appId: '70', phase: 'before-bridge', extra: 1 }]
        ]
      ],
      [
        RUST_STEAMLAUNCH_INSTALL,
        [[{ appId: '70', args: { path: '/g' } }], [{ appId: '70', args: {} }]],
        [
          [{ appId: '70' }],
          [{ appId: '70', args: [] }],
          [{ appId: '70', args: 'x' }],
          [{ appId: '7x', args: {} }]
        ]
      ],
      [
        RUST_STEAMLAUNCH_UNINSTALL,
        [[{ appId: '70', facts: { roots: { steamRoot: '/s' } } }]],
        [
          [{ appId: '70' }],
          [{ appId: '70', facts: null }],
          [{ appId: '70', facts: [] }]
        ]
      ],
      [
        RUST_STEAMLAUNCH_UPDATE,
        [
          [{ appId: '70', unattended: true }],
          [{ appId: '70', unattended: false, optInDlc: ['71', '72'] }]
        ],
        [
          [{ appId: '70' }],
          [{ appId: '70', unattended: 'yes' }],
          [{ appId: '70', unattended: true, optInDlc: [71] }],
          [{ appId: '70', unattended: true, steamOptInDlc: ['71'] }]
        ]
      ],
      [
        RUST_STEAMLAUNCH_ROUTE,
        [
          ...[
            'launch',
            'install',
            'uninstall',
            'update',
            'repair',
            'move',
            'bridge-route',
            'bottle-eligible',
            'is-native'
          ].map((op) => [{ appId: '70', op }]),
          [{ appId: '70', op: 'bridge-route', windowsBuildChosen: true }]
        ],
        [
          [{ appId: '70' }],
          [{ appId: '70', op: 'teleport' }],
          [{ appId: '70', op: 'launch', windowsBuildChosen: 'yes' }],
          [{ appId: '70', op: 'launch', extra: 1 }]
        ]
      ]
    ]

    it('lists its channels in RUST_INVOKE_CHANNELS, sorted', () => {
      for (const channel of RUST_STEAMLAUNCH_CHANNELS) {
        expect(RUST_INVOKE_CHANNELS).toContain(channel)
      }
      expect([...RUST_STEAMLAUNCH_CHANNELS]).toEqual(
        [...RUST_STEAMLAUNCH_CHANNELS].sort()
      )
    })

    it.each(CASES)(
      '%s accepts its payload and refuses drift',
      (channel, good, bad) => {
        const schema = rustInvokeArgs[channel]
        for (const args of good) {
          expect(schema.safeParse(args).success).toBe(true)
        }
        for (const args of bad) {
          expect(schema.safeParse(args).success).toBe(false)
        }
      }
    )

    it('has a case for every channel', () => {
      expect(CASES.map(([channel]) => channel).sort()).toEqual([
        ...RUST_STEAMLAUNCH_CHANNELS
      ])
    })
  })

  describe('steam bridge ops (Phase 95, 95-01)', () => {
    // 96.2-11: a well-formed launch payload (the crate's `LaunchInput`), `over` applied on top. A launch with a helper, an
    // install root and a wine log; the drift cases below each break one member or one bound.
    const launchPayload = (over: Record<string, unknown> = {}) => ({
      appId: '206060',
      offline: false,
      title: 'Launch Fixture',
      exePath: '/bottle/drive_c/Game/Fixture.exe',
      installRoot: '/bottle/drive_c/Game',
      helper: {
        shimPaths: ['/bottle/drive_c/Game/steam_api.dll'],
        fixLines: ['fix.wgl.hideExtensions=WGL_ARB_create_context*'],
        interfaceVersions: [{ family: 'SteamUser', version: 'SteamUser019' }]
      },
      settings: {
        wineVersion: { bin: '/cx/bin/wine', name: 'CrossOver' },
        enviromentOptions: [{ key: 'A', value: '1' }],
        wineCrossoverBottle: 'GameLibSteamBridge-206060'
      },
      redistSettings: { wineCrossoverBottle: 'GameLibSteamBridge-206060' },
      commandParts: ['/bottle/drive_c/Game/Fixture.exe', '-windowed'],
      startFolder: '/bottle/drive_c/Game',
      facts: {
        protectedNames: ['GameLibSteam'],
        drmRunnerBinDir: null,
        registeredWineserverBin: null,
        hintWineBins: []
      },
      arms: { withoutSteam: false, drm: false, overlay: false },
      wineLog: { path: '/logs/206060.wine.log' },
      overlayShimLines: ['DYLD_INSERT_LIBRARIES=/shim.dylib'],
      ...over
    })
    const withoutMember = (member: string) => {
      const { [member]: _gone, ...rest } = launchPayload() as Record<
        string,
        unknown
      >
      return rest
    }

    const CASES: [
      (typeof RUST_STEAMBRIDGE_CHANNELS)[number],
      unknown[][],
      unknown[][]
    ][] = [
      [
        RUST_STEAMBRIDGE_PLACE_SHIM,
        [
          [{ appId: '1000000', gameExePath: '/b/Game.exe' }],
          [{ appId: 'not-numeric', gameExePath: '/b/Game.exe' }],
          [
            {
              appId: '1000000',
              gameExePath: '/b/Game.exe',
              bottleName: 'GameLibSteamBridge-1000000',
              persistedInterfaceVersions: { SteamUser: 'SteamUser023' },
              persistedOriginalFingerprints: {
                'drive_c/steam_api.dll': { size: 43, sha1: '0'.repeat(40) }
              },
              gameInstallRoot: '/b/g'
            }
          ]
        ],
        [
          [],
          [{}],
          [{ appId: '1000000' }],
          [{ gameExePath: '/b/Game.exe' }],
          [{ appId: 1000000, gameExePath: '/b/Game.exe' }],
          [{ appId: '9'.repeat(65), gameExePath: '/b/Game.exe' }],
          [{ appId: '1', gameExePath: 'x'.repeat(4097) }],
          [{ appId: '1', gameExePath: '/b/Game.exe', bottleName: 7 }],
          [
            {
              appId: '1',
              gameExePath: '/b/Game.exe',
              bottleName: 'x'.repeat(257)
            }
          ],
          [
            {
              appId: '1',
              gameExePath: '/b/Game.exe',
              persistedInterfaceVersions: []
            }
          ],
          [
            {
              appId: '1',
              gameExePath: '/b/Game.exe',
              persistedInterfaceVersions: { a: 1 }
            }
          ],
          [
            {
              appId: '1',
              gameExePath: '/b/Game.exe',
              persistedOriginalFingerprints: { k: { size: -1, sha1: 'a' } }
            }
          ],
          [
            {
              appId: '1',
              gameExePath: '/b/Game.exe',
              persistedOriginalFingerprints: {
                k: { size: 1, sha1: 'a', extra: 1 }
              }
            }
          ],
          [
            {
              appId: '1',
              gameExePath: '/b/Game.exe',
              shimSourcePath: '/tmp/evil.dll'
            }
          ],
          [
            {
              appId: '1',
              gameExePath: '/b/Game.exe',
              shim64SourcePath: '/tmp/evil.dll'
            }
          ],
          [{ appId: '1', gameExePath: '/b/Game.exe' }, {}]
        ]
      ],
      // 95.2-06: the whole bridge install and its owed finish. The tuple is looser than the crate (exactly one of
      // `bottleSettings` and `redistSkipped`, the per-game bottle and the removal bounds are the crate's rules).
      [
        RUST_STEAMBRIDGE_INSTALL,
        [
          [
            {
              appId: '1000000',
              installArgs: { path: '/Games', platformToInstall: 'Windows' },
              bottleSettings: {
                wineCrossoverBottle: 'GameLibSteamBridge-1000000'
              },
              wineserverBinDir: '/opt/cx/bin',
              removal: {
                knownInstalls: null,
                selfKey: 'k',
                protectedRoots: ['/Games'],
                protectedNames: ['Steam']
              }
            }
          ],
          [
            {
              appId: '1000000',
              installArgs: {},
              redistSkipped: 'no redists',
              removal: {}
            }
          ],
          // Looser than the crate: a non-numeric app id reaches the crate's own refusal.
          [{ appId: 'not-numeric', installArgs: {}, removal: {} }]
        ],
        [
          [],
          [{}],
          // a missing removal, a missing install args
          [{ appId: '1000000', installArgs: {} }],
          [{ appId: '1000000', removal: {} }],
          [{ installArgs: {}, removal: {} }],
          // wrong types
          [{ appId: 1000000, installArgs: {}, removal: {} }],
          [{ appId: '1000000', installArgs: [], removal: {} }],
          [{ appId: '1000000', installArgs: {}, removal: [] }],
          [{ appId: '1000000', installArgs: {}, removal: null }],
          [
            {
              appId: '1000000',
              installArgs: {},
              removal: {},
              bottleSettings: []
            }
          ],
          [
            {
              appId: '1000000',
              installArgs: {},
              removal: {},
              bottleSettings: 'GameLibSteamBridge-1000000'
            }
          ],
          [
            {
              appId: '1000000',
              installArgs: {},
              removal: {},
              wineserverBinDir: 5
            }
          ],
          [
            {
              appId: '1000000',
              installArgs: {},
              removal: {},
              wineserverBinDir: '/'.padEnd(4098, 'a')
            }
          ],
          [
            {
              appId: '1000000',
              installArgs: {},
              removal: {},
              redistSkipped: 'r'.repeat(513)
            }
          ],
          // an over-long app id
          [{ appId: '9'.repeat(65), installArgs: {}, removal: {} }],
          // the strict object: an unknown member, a planted bottle name among them, is refused
          [
            {
              appId: '1000000',
              installArgs: {},
              removal: {},
              bottleName: 'x'
            }
          ],
          [{ appId: '1000000', installArgs: {}, removal: {} }, {}]
        ]
      ],
      [
        RUST_STEAMBRIDGE_INSTALL_FINISH,
        [[{ appId: '1000000' }], [{ appId: 'not-numeric' }]],
        [
          [],
          [{}],
          [{ appId: 1000000 }],
          [{ appId: '9'.repeat(65) }],
          [{ appId: '1000000', extra: 1 }],
          [{ appId: '1000000' }, {}]
        ]
      ],
      [
        RUST_STEAMBRIDGE_REDIST_INSTALL,
        [
          [
            {
              appId: '1000000',
              bottleSettings: {
                wineCrossoverBottle: 'GameLibSteamBridge-1000000'
              }
            }
          ],
          [
            {
              appId: '1000000',
              bottleSettings: {},
              allowLogon: true,
              wineserverBinDir: '/opt/cx/bin'
            }
          ],
          // Looser than the crate: a non-numeric app id and any bottle reach the crate's own refusal.
          [{ appId: 'not-numeric', bottleSettings: { a: 1 } }]
        ],
        [
          [],
          [{}],
          [{ appId: '1000000' }],
          [{ bottleSettings: {} }],
          [{ appId: 1000000, bottleSettings: {} }],
          [{ appId: '1000000', bottleSettings: null }],
          [{ appId: '1000000', bottleSettings: [] }],
          [{ appId: '1000000', bottleSettings: 'GameLibSteamBridge-1000000' }],
          [{ appId: '1000000', bottleSettings: {}, allowLogon: 'yes' }],
          [{ appId: '1000000', bottleSettings: {}, wineserverBinDir: 5 }],
          [
            {
              appId: '1000000',
              bottleSettings: {},
              wineserverBinDir: '/'.padEnd(4098, 'a')
            }
          ],
          [{ appId: '9'.repeat(65), bottleSettings: {} }],
          // The strict object: an unknown member, a planted bottle name among them, is refused.
          [{ appId: '1000000', bottleSettings: {}, bottleName: 'x' }],
          [{ appId: '1000000', bottleSettings: {} }, {}]
        ]
      ],
      // 96.1-06: the bottle stop family takes one strict object whose members depend on the mode in the crate (the schema
      // holds the shapes and bounds), and the exit settle takes one strict { action, appId, bottleName?, delayMs? }.
      [
        RUST_STEAMBRIDGE_BOTTLE_STOP,
        [
          [{ appId: '206060', mode: 'stop', facts: BOTTLE_FACTS }],
          [
            {
              appId: '206060',
              mode: 'kill',
              timeoutMs: 15000,
              facts: BOTTLE_FACTS
            }
          ],
          [
            {
              appId: '206060',
              mode: 'end',
              bottleName: 'GameLibSteamBridge-206060',
              timeoutMs: 10000,
              engineHint: '/cx/bin/wineserver',
              facts: BOTTLE_FACTS
            }
          ],
          [
            {
              appId: '206060',
              mode: 'end-with',
              bottleName: 'GameLibSteamBridge-206060',
              timeoutMs: 10000,
              runnerBinDir: '/runner/bin',
              facts: {
                protectedNames: ['GameLibSteam'],
                drmRunnerBinDir: '/drm/bin',
                registeredWineserverBin: '/eng/wineserver',
                hintWineBins: ['/cx/bin/wine']
              }
            }
          ]
        ],
        [
          [],
          [{}],
          [{ appId: '206060', mode: 'stop' }],
          // A wrong mode word, a wrong type, an over-long string, an unknown member and an extra argument.
          [{ appId: '206060', mode: 'delete', facts: BOTTLE_FACTS }],
          [{ appId: 206060, mode: 'stop', facts: BOTTLE_FACTS }],
          [{ appId: '9'.repeat(65), mode: 'stop', facts: BOTTLE_FACTS }],
          [{ appId: '206060', mode: 'stop', facts: BOTTLE_FACTS, extra: 1 }],
          [{ appId: '206060', mode: 'stop', facts: BOTTLE_FACTS }, {}],
          // The bound's type and ceiling, and a bottle name or path over its length.
          [
            {
              appId: '206060',
              mode: 'kill',
              timeoutMs: 300001,
              facts: BOTTLE_FACTS
            }
          ],
          [
            {
              appId: '206060',
              mode: 'kill',
              timeoutMs: '15000',
              facts: BOTTLE_FACTS
            }
          ],
          [
            {
              appId: '206060',
              mode: 'end',
              bottleName: 'n'.repeat(257),
              timeoutMs: 1,
              facts: BOTTLE_FACTS
            }
          ],
          [
            {
              appId: '206060',
              mode: 'end',
              timeoutMs: 1,
              engineHint: 'h'.repeat(4097),
              facts: BOTTLE_FACTS
            }
          ],
          // The facts: a missing member, an unknown member, a ninth protected name, a 17th hint, an over-long path.
          [
            {
              appId: '206060',
              mode: 'stop',
              facts: { protectedNames: [], hintWineBins: [] }
            }
          ],
          [
            {
              appId: '206060',
              mode: 'stop',
              facts: { ...BOTTLE_FACTS, surprise: true }
            }
          ],
          [
            {
              appId: '206060',
              mode: 'stop',
              facts: { ...BOTTLE_FACTS, protectedNames: Array(9).fill('x') }
            }
          ],
          [
            {
              appId: '206060',
              mode: 'stop',
              facts: { ...BOTTLE_FACTS, hintWineBins: Array(17).fill('/x') }
            }
          ],
          [
            {
              appId: '206060',
              mode: 'stop',
              facts: { ...BOTTLE_FACTS, drmRunnerBinDir: 'p'.repeat(4097) }
            }
          ]
        ]
      ],
      [
        RUST_STEAMBRIDGE_BOTTLE_SETTLE,
        [
          [
            {
              action: 'schedule',
              appId: '206060',
              bottleName: 'GameLibSteamBridge-206060'
            }
          ],
          [
            {
              action: 'schedule',
              appId: '206060',
              bottleName: 'GameLibSteamBridge-206060',
              delayMs: 600000
            }
          ],
          [{ action: 'cancel', appId: '206060' }]
        ],
        [
          [],
          [{}],
          [{ action: 'cancel' }],
          [{ action: 'fire', appId: '206060' }],
          [{ action: 'cancel', appId: 206060 }],
          [{ action: 'cancel', appId: '9'.repeat(65) }],
          [{ action: 'cancel', appId: '206060', extra: 1 }],
          [{ action: 'cancel', appId: '206060' }, {}],
          [
            { action: 'schedule', appId: '206060', bottleName: 'n'.repeat(257) }
          ],
          [
            {
              action: 'schedule',
              appId: '206060',
              bottleName: 'GameLibSteamBridge-206060',
              delayMs: 600001
            }
          ],
          [
            {
              action: 'schedule',
              appId: '206060',
              bottleName: 'GameLibSteamBridge-206060',
              delayMs: -1
            }
          ]
        ]
      ],
      // 96.1-07: the provision of one app's own per-game bottle, its cancel and the discard. `fallbackEngine` and
      // `fallbackPinId` come together or not at all, both opaque objects are objects, and the cancel id follows the engine's rule.
      [
        RUST_STEAMBRIDGE_BOTTLE_PROVISION,
        [
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              hintWineBins: []
            }
          ],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              wineVersionType: 'crossover',
              fallbackEngine: { label: 'Wine' },
              fallbackPinId: 'pin-1',
              fallbackSettings: { wineVersion: { name: 'x' } },
              createTimeoutMs: 300000,
              hintWineBins: ['/cx/bin/wine'],
              cancelId: 'a_b-1'.padEnd(64, 'z'),
              aborted: false
            }
          ],
          // The settings' ceiling itself (the compact JSON `{"blob":"…"}` is 11 characters of frame).
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              fallbackEngine: {},
              fallbackPinId: 'p',
              fallbackSettings: { blob: 'x'.repeat(65536 - 11) },
              hintWineBins: []
            }
          ]
        ],
        [
          [],
          [{}],
          [{ bottleName: 'GameLibSteamBridge-206060' }],
          [{ bottleName: 7, hintWineBins: [] }],
          [
            {
              bottleName: 'n'.repeat(257),
              hintWineBins: []
            }
          ],
          // A path is not an argument, and an unknown member or an extra argument is refused.
          [{ path: '/tmp/x', hintWineBins: [] }],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              hintWineBins: [],
              extra: 1
            }
          ],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              hintWineBins: []
            },
            {}
          ],
          // The opaque objects are objects (not arrays, null or text).
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              fallbackEngine: {},
              fallbackPinId: 'p',
              fallbackSettings: [],
              hintWineBins: []
            }
          ],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              fallbackEngine: {},
              fallbackPinId: 'p',
              fallbackSettings: null,
              hintWineBins: []
            }
          ],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              fallbackEngine: {},
              fallbackPinId: 'p',
              fallbackSettings: 'x',
              hintWineBins: []
            }
          ],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              fallbackEngine: [],
              fallbackPinId: 'p',
              fallbackSettings: {},
              hintWineBins: []
            }
          ],
          // Both or neither: an engine without its pin, a pin without its engine.
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              fallbackEngine: {},
              fallbackSettings: {},
              hintWineBins: []
            }
          ],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              fallbackPinId: 'p',
              hintWineBins: []
            }
          ],
          // Settings belong to the built-in arm alone: with no engine, or the engine without them.
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              fallbackSettings: {},
              hintWineBins: []
            }
          ],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              fallbackEngine: {},
              fallbackPinId: 'p',
              hintWineBins: []
            }
          ],
          // Over the ceiling.
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              fallbackEngine: {},
              fallbackPinId: 'p',
              fallbackSettings: { blob: 'x'.repeat(65536) },
              hintWineBins: []
            }
          ],
          // Bounds: the cancel id's rule, the create bound's ceiling, the pin, the engine type and the hint list.
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              hintWineBins: [],
              cancelId: 'bad id'
            }
          ],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              hintWineBins: [],
              cancelId: ''
            }
          ],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              hintWineBins: [],
              cancelId: 'a'.repeat(65)
            }
          ],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              hintWineBins: [],
              createTimeoutMs: 300001
            }
          ],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              hintWineBins: [],
              createTimeoutMs: -1
            }
          ],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              hintWineBins: [],
              wineVersionType: 't'.repeat(65)
            }
          ],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              fallbackEngine: {},
              fallbackPinId: 'p'.repeat(129),
              fallbackSettings: {},
              hintWineBins: []
            }
          ],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              hintWineBins: Array(17).fill('/x')
            }
          ],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              hintWineBins: ['h'.repeat(4097)]
            }
          ],
          [
            {
              bottleName: 'GameLibSteamBridge-206060',
              hintWineBins: [],
              aborted: 'yes'
            }
          ]
        ]
      ],
      [
        RUST_STEAMBRIDGE_BOTTLE_PROVISION_CANCEL,
        [[{ cancelId: 'c-1' }], [{ cancelId: 'a'.repeat(64) }]],
        [
          [],
          [{}],
          [{ cancelId: 'bad id' }],
          [{ cancelId: '' }],
          [{ cancelId: 'a'.repeat(65) }],
          [{ cancelId: 7 }],
          [{ cancelId: 'c-1', extra: 1 }],
          [{ cancelId: 'c-1' }, {}]
        ]
      ],
      [
        RUST_STEAMBRIDGE_BOTTLE_DISCARD,
        [[{ bottleName: 'GameLibSteamBridge-206060' }]],
        [
          [],
          [{}],
          [{ bottleName: 7 }],
          [{ bottleName: 'n'.repeat(257) }],
          [{ bottleName: 'GameLibSteamBridge-206060', extra: 1 }],
          [{ path: '/tmp/x' }],
          [{ bottleName: 'GameLibSteamBridge-206060' }, {}]
        ]
      ],
      // 96-13: the quit dialog's hosting question takes no argument; the per-app stop takes exactly one strict object.
      [RUST_STEAMBRIDGE_HELPER_HOSTING, [[]], [[{}], [null], [1], [{}, {}]]],
      [
        RUST_STEAMBRIDGE_HELPER_STOP,
        [[{ appId: '206060' }], [{ appId: 'not-numeric' }]],
        [
          [],
          [{}],
          [{ appId: 206060 }],
          [{ appId: '9'.repeat(65) }],
          [{ appId: '206060', extra: 1 }],
          [{ appId: '206060' }, {}]
        ]
      ],
      // 96-15: a bridged Play's helper readiness takes one strict { appId, offline }; the guard reading and the Play-here kick
      // take one strict { appId }, and the kick's is one to ten digits.
      [
        RUST_STEAMBRIDGE_HELPER_ENSURE,
        [
          [{ appId: '206060', offline: false }],
          [{ appId: '206060', offline: true }]
        ],
        [
          [],
          [{}],
          [{ appId: '206060' }],
          [{ offline: false }],
          [{ appId: 206060, offline: false }],
          [{ appId: '206060', offline: 'no' }],
          [{ appId: '9'.repeat(65), offline: false }],
          [{ appId: '206060', offline: false, extra: 1 }],
          [{ appId: '206060', offline: false }, {}]
        ]
      ],
      [
        RUST_STEAMBRIDGE_OTHER_SESSION,
        [[{ appId: '206060' }], [{ appId: 'not-numeric' }]],
        [
          [],
          [{}],
          [{ appId: 206060 }],
          [{ appId: '9'.repeat(65) }],
          [{ appId: '206060', extra: 1 }],
          [{ appId: '206060' }, {}]
        ]
      ],
      [
        RUST_STEAMBRIDGE_PLAY_HERE,
        [[{ appId: '1' }], [{ appId: '1234567890' }]],
        [
          [],
          [{}],
          [{ appId: 206060 }],
          [{ appId: '12345678901' }],
          [{ appId: '' }],
          [{ appId: '12a' }],
          [{ appId: '-1' }],
          [{ appId: '206060', extra: 1 }],
          [{ appId: '206060' }, {}]
        ]
      ],
      [
        RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE,
        [
          [{ appId: '70', offline: true }],
          [{ appId: '4294967295', offline: false }]
        ],
        [
          [],
          [{}],
          [{ appId: '70' }],
          [{ offline: true }],
          [{ appId: 70, offline: true }],
          [{ appId: '7x', offline: true }],
          [{ appId: '4294967296', offline: true }],
          [{ appId: '70', offline: 'yes' }],
          [{ appId: '70', offline: true, extra: 1 }],
          [{ appId: '70', offline: true }, {}]
        ]
      ],
      // 96.2-11: the launch takes one strict object whose lists carry the crate's caps; `helper`, `installRoot` and `wineLog` are
      // null for a launch without them. The Stop and the phase query take one strict { appId } (the crate checks the digits).
      [
        RUST_STEAMBRIDGE_LAUNCH,
        [
          [launchPayload()],
          [launchPayload({ helper: null, installRoot: null, wineLog: null })],
          [
            launchPayload({
              commandParts: Array.from({ length: 256 }, () => 'a'),
              overlayShimLines: Array.from({ length: 64 }, () => 'x'),
              title: 't'.repeat(512),
              helper: {
                shimPaths: Array.from({ length: 8 }, () => '/a'),
                fixLines: Array.from({ length: 64 }, () => 'f'.repeat(1024)),
                interfaceVersions: Array.from({ length: 64 }, () => ({
                  family: 'F'.repeat(256),
                  version: 'V'.repeat(256)
                }))
              }
            })
          ]
        ],
        [
          [],
          [{}],
          [null],
          [launchPayload(), {}],
          [launchPayload({ extra: 1 })],
          [withoutMember('arms')],
          [withoutMember('settings')],
          [withoutMember('installRoot')],
          [launchPayload({ appId: 206060 })],
          [launchPayload({ appId: '9'.repeat(65) })],
          [launchPayload({ offline: 'no' })],
          [launchPayload({ title: 't'.repeat(513) })],
          [launchPayload({ exePath: 'p'.repeat(4097) })],
          [launchPayload({ startFolder: 7 })],
          [
            launchPayload({
              commandParts: Array.from({ length: 257 }, () => 'a')
            })
          ],
          [launchPayload({ commandParts: ['a'.repeat(4097)] })],
          [
            launchPayload({
              overlayShimLines: Array.from({ length: 65 }, () => 'x')
            })
          ],
          [
            launchPayload({
              helper: {
                shimPaths: [],
                fixLines: [],
                interfaceVersions: [],
                extra: 1
              }
            })
          ],
          [
            launchPayload({
              helper: {
                shimPaths: Array.from({ length: 9 }, () => '/a'),
                fixLines: [],
                interfaceVersions: []
              }
            })
          ],
          [
            launchPayload({
              helper: {
                shimPaths: [],
                fixLines: Array.from({ length: 65 }, () => 'f'),
                interfaceVersions: []
              }
            })
          ],
          [
            launchPayload({
              helper: {
                shimPaths: [],
                fixLines: [],
                interfaceVersions: Array.from({ length: 65 }, () => ({
                  family: 'F',
                  version: 'V'
                }))
              }
            })
          ],
          [
            launchPayload({
              helper: {
                shimPaths: [],
                fixLines: [],
                interfaceVersions: [{ family: 'F', version: 'V', extra: 1 }]
              }
            })
          ],
          [launchPayload({ settings: [] })],
          [launchPayload({ settings: null })],
          [launchPayload({ redistSettings: 'x' })],
          [launchPayload({ redistSettings: { blob: 'x'.repeat(65536) } })],
          [launchPayload({ arms: { withoutSteam: false, drm: false } })],
          [
            launchPayload({
              arms: {
                withoutSteam: false,
                drm: false,
                overlay: false,
                extra: 1
              }
            })
          ],
          [launchPayload({ wineLog: { path: 7 } })],
          [launchPayload({ wineLog: { path: '/l', extra: 1 } })],
          [
            launchPayload({
              facts: {
                protectedNames: Array.from({ length: 9 }, () => 'n'),
                drmRunnerBinDir: null,
                registeredWineserverBin: null,
                hintWineBins: []
              }
            })
          ],
          [launchPayload({ facts: {} })]
        ]
      ],
      [
        RUST_STEAMBRIDGE_SESSION_PHASE,
        [[{ appId: '206060' }], [{ appId: 'not-numeric' }]],
        [
          [],
          [{}],
          [{ appId: 206060 }],
          [{ appId: '9'.repeat(65) }],
          [{ appId: '206060', extra: 1 }],
          [{ appId: '206060' }, {}]
        ]
      ],
      [
        RUST_STEAMBRIDGE_SESSION_STOP,
        [[{ appId: '206060' }], [{ appId: 'not-numeric' }]],
        [
          [],
          [{}],
          [{ appId: 206060 }],
          [{ appId: '9'.repeat(65) }],
          [{ appId: '206060', extra: 1 }],
          [{ appId: '206060' }, {}]
        ]
      ],
      [
        RUST_STEAMBRIDGE_REMOVE_ALL_COPIES,
        [
          [
            {
              appName: '1000000',
              removal: {
                knownInstalls: [{ key: 'gog:x', path: '/Games/X' }],
                selfKey: 'steam:1000000',
                protectedRoots: ['/home/u'],
                protectedNames: []
              },
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              }
            }
          ],
          // A root the TS could not resolve is `null`: the crate refuses that copy and sweeps the rest.
          [
            {
              appName: '1000000',
              removal: {},
              observe: {
                roots: {
                  steamRoot: '/steam',
                  bottleSteamappsRoot: null,
                  bridgeSteamappsRoot: '/bridge/steamapps'
                },
                bridgeAuthoritative: true
              }
            }
          ],
          // Looser than the crate: a non-numeric name answers `invalid appId` from the crate and calls nothing.
          [
            {
              appName: 'not-numeric',
              removal: {},
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              }
            }
          ]
        ],
        [
          [],
          [{}],
          [{ appName: '1000000' }],
          [{ appName: '1000000', removal: {} }],
          [
            {
              appName: 1000000,
              removal: {},
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              }
            }
          ],
          // The uninstall's own member name is not this channel's.
          [
            {
              appId: '1000000',
              removal: {},
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              }
            }
          ],
          [
            {
              appName: '9'.repeat(65),
              removal: {},
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              }
            }
          ],
          // The observe object: roots need a steamRoot, the flag is required and the object is strict.
          [
            {
              appName: '1000000',
              removal: {},
              observe: { roots: {}, bridgeAuthoritative: false }
            }
          ],
          [
            {
              appName: '1000000',
              removal: {},
              observe: { roots: { steamRoot: '/steam' } }
            }
          ],
          [
            {
              appName: '1000000',
              removal: {},
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false,
                source: 'native'
              }
            }
          ],
          [
            {
              appName: '1000000',
              removal: 'steam:1000000',
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              }
            }
          ],
          // The strict object: a planted bottle, by any name, is refused (T-96.3-30).
          [
            {
              appName: '1000000',
              removal: {},
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              },
              bottle: 'GameLibSteamBridge'
            }
          ],
          [
            {
              appName: '1000000',
              removal: {},
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              },
              bottleName: '../x'
            }
          ],
          // Two arguments: the channel takes exactly one object.
          [
            {
              appName: '1000000',
              removal: {},
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              }
            },
            {}
          ]
        ]
      ],
      [
        RUST_STEAMBRIDGE_UNINSTALL,
        [
          [
            {
              appId: '1000000',
              removal: {
                knownInstalls: [{ key: 'gog:x', path: '/Games/X' }],
                selfKey: 'steam:1000000',
                protectedRoots: ['/home/u'],
                protectedNames: []
              },
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              }
            }
          ],
          [
            {
              appId: '1000000',
              removal: {},
              observe: {
                roots: {
                  steamRoot: '/steam',
                  bottleSteamappsRoot: null,
                  bridgeSteamappsRoot: '/bridge/steamapps'
                },
                bridgeAuthoritative: true
              }
            }
          ],
          // Looser than the crate: a non-numeric app id reaches the engine's own name guard.
          [
            {
              appId: 'not-numeric',
              removal: {},
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              }
            }
          ]
        ],
        [
          [],
          [{}],
          [{ appId: '1000000' }],
          [{ appId: '1000000', removal: {} }],
          [
            {
              appId: 1000000,
              removal: {},
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              }
            }
          ],
          [
            {
              appId: '9'.repeat(65),
              removal: {},
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              }
            }
          ],
          // The observe object: roots need a steamRoot, the flag is required and the object is strict.
          [
            {
              appId: '1000000',
              removal: {},
              observe: { roots: {}, bridgeAuthoritative: false }
            }
          ],
          [
            {
              appId: '1000000',
              removal: {},
              observe: { roots: { steamRoot: '/steam' } }
            }
          ],
          [
            {
              appId: '1000000',
              removal: {},
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false,
                source: 'native'
              }
            }
          ],
          [
            {
              appId: '1000000',
              removal: 'steam:1000000',
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              }
            }
          ],
          // The strict object: a planted bottle, by any name, is refused (T-95.3-13).
          [
            {
              appId: '1000000',
              removal: {},
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              },
              bottle: 'GameLibSteamBridge'
            }
          ],
          [
            {
              appId: '1000000',
              removal: {},
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              },
              bottleName: '../x'
            }
          ],
          [
            {
              appId: '1000000',
              removal: {},
              observe: {
                roots: { steamRoot: '/steam' },
                bridgeAuthoritative: false
              }
            },
            {}
          ]
        ]
      ],
      [
        // 95.3-10: the bridge update. One flat strict object; the crate's exactly-one-of rule on settings and skip reason
        // stays the crate's, so the schema takes either.
        RUST_STEAMBRIDGE_UPDATE,
        [
          [
            {
              appId: '1000000',
              running: false,
              unattended: false,
              optInDlc: null,
              redistSkipped: 'no engine'
            }
          ],
          [
            {
              appId: '1000000',
              running: false,
              unattended: true,
              optInDlc: [],
              bottleSettings: {
                wineCrossoverBottle: 'GameLibSteamBridge-1000000'
              },
              wineserverBinDir: '/opt/cx/bin'
            }
          ],
          [
            {
              appId: '1000000',
              running: true,
              unattended: false,
              optInDlc: ['1000001', '4294967295'],
              bottleSettings: {}
            }
          ],
          // Looser than the crate: a non-numeric app id reaches the op's own bottle rule.
          [
            {
              appId: 'not-numeric',
              running: false,
              unattended: false,
              optInDlc: null,
              redistSkipped: 'r'
            }
          ]
        ],
        [
          [],
          [{}],
          [{ appId: '1000000' }],
          [{ appId: '1000000', running: false }],
          [
            {
              appId: 1000000,
              running: false,
              unattended: false,
              optInDlc: null,
              redistSkipped: 'r'
            }
          ],
          [
            {
              appId: '9'.repeat(65),
              running: false,
              unattended: false,
              optInDlc: null,
              redistSkipped: 'r'
            }
          ],
          [
            {
              appId: '1000000',
              running: 'no',
              unattended: false,
              optInDlc: null,
              redistSkipped: 'r'
            }
          ],
          // The opt-in DLC set: digit strings of a u32, each once, at most 1024, an array or null.
          [
            {
              appId: '1000000',
              running: false,
              unattended: false,
              optInDlc: 5,
              redistSkipped: 'r'
            }
          ],
          [
            {
              appId: '1000000',
              running: false,
              unattended: false,
              optInDlc: ['5x'],
              redistSkipped: 'r'
            }
          ],
          [
            {
              appId: '1000000',
              running: false,
              unattended: false,
              optInDlc: ['4294967296'],
              redistSkipped: 'r'
            }
          ],
          [
            {
              appId: '1000000',
              running: false,
              unattended: false,
              optInDlc: ['5', '5'],
              redistSkipped: 'r'
            }
          ],
          [
            {
              appId: '1000000',
              running: false,
              unattended: false,
              optInDlc: Array.from({ length: 1025 }, (_, i) => String(i + 1)),
              redistSkipped: 'r'
            }
          ],
          // Bounds and types of the optional members.
          [
            {
              appId: '1000000',
              running: false,
              unattended: false,
              optInDlc: null,
              bottleSettings: 'not an object'
            }
          ],
          [
            {
              appId: '1000000',
              running: false,
              unattended: false,
              optInDlc: null,
              bottleSettings: [],
              wineserverBinDir: '/x'
            }
          ],
          [
            {
              appId: '1000000',
              running: false,
              unattended: false,
              optInDlc: null,
              bottleSettings: {},
              wineserverBinDir: '/'.repeat(4097)
            }
          ],
          [
            {
              appId: '1000000',
              running: false,
              unattended: false,
              optInDlc: null,
              redistSkipped: 'r'.repeat(513)
            }
          ],
          // The strict object: a planted bottle, by any name, is refused.
          [
            {
              appId: '1000000',
              running: false,
              unattended: false,
              optInDlc: null,
              redistSkipped: 'r',
              bottle: 'GameLibSteamBridge'
            }
          ],
          [
            {
              appId: '1000000',
              running: false,
              unattended: false,
              optInDlc: null,
              redistSkipped: 'r',
              bottleName: '../x'
            }
          ],
          [
            {
              appId: '1000000',
              running: false,
              unattended: false,
              optInDlc: null,
              redistSkipped: 'r'
            },
            {}
          ]
        ]
      ],
      [
        // 95.3-10: the bridge verify. One flat strict object, no opt-in set and no `unattended`; `busy` is whether an install or
        // update of the app is in flight on the TS side.
        RUST_STEAMBRIDGE_VERIFY,
        [
          [
            {
              appId: '1000000',
              running: false,
              busy: false,
              redistSkipped: 'no engine'
            }
          ],
          [
            {
              appId: '1000000',
              running: true,
              busy: true,
              bottleSettings: {
                wineCrossoverBottle: 'GameLibSteamBridge-1000000'
              },
              wineserverBinDir: '/opt/cx/bin'
            }
          ],
          [
            {
              appId: 'not-numeric',
              running: false,
              busy: false,
              bottleSettings: {}
            }
          ]
        ],
        [
          [],
          [{}],
          [{ appId: '1000000' }],
          [{ appId: '1000000', running: false }],
          [{ appId: '1000000', busy: false }],
          [{ appId: 1000000, running: false, busy: false, redistSkipped: 'r' }],
          [
            {
              appId: '9'.repeat(65),
              running: false,
              busy: false,
              redistSkipped: 'r'
            }
          ],
          [
            { appId: '1000000', running: 'no', busy: false, redistSkipped: 'r' }
          ],
          [{ appId: '1000000', running: false, busy: 1, redistSkipped: 'r' }],
          [
            {
              appId: '1000000',
              running: false,
              busy: false,
              bottleSettings: 'not an object'
            }
          ],
          [
            {
              appId: '1000000',
              running: false,
              busy: false,
              bottleSettings: [],
              wineserverBinDir: '/x'
            }
          ],
          [
            {
              appId: '1000000',
              running: false,
              busy: false,
              bottleSettings: {},
              wineserverBinDir: '/'.repeat(4097)
            }
          ],
          [
            {
              appId: '1000000',
              running: false,
              busy: false,
              redistSkipped: 'r'.repeat(513)
            }
          ],
          // The strict object: an opt-in set, `unattended` or a planted bottle is refused.
          [
            {
              appId: '1000000',
              running: false,
              busy: false,
              redistSkipped: 'r',
              optInDlc: null
            }
          ],
          [
            {
              appId: '1000000',
              running: false,
              busy: false,
              redistSkipped: 'r',
              unattended: false
            }
          ],
          [
            {
              appId: '1000000',
              running: false,
              busy: false,
              redistSkipped: 'r',
              bottle: 'GameLibSteamBridge'
            }
          ],
          [
            {
              appId: '1000000',
              running: false,
              busy: false,
              redistSkipped: 'r'
            },
            {}
          ]
        ]
      ]
    ]

    it('lists its channels in RUST_INVOKE_CHANNELS, sorted', () => {
      for (const channel of RUST_STEAMBRIDGE_CHANNELS) {
        expect(RUST_INVOKE_CHANNELS).toContain(channel)
      }
      expect([...RUST_STEAMBRIDGE_CHANNELS]).toEqual(
        [...RUST_STEAMBRIDGE_CHANNELS].sort()
      )
    })

    it.each(CASES)(
      '%s accepts its payload and refuses drift',
      (channel, good, bad) => {
        const schema = rustInvokeArgs[channel]
        for (const args of good) {
          expect(schema.safeParse(args).success).toBe(true)
        }
        for (const args of bad) {
          expect(schema.safeParse(args).success).toBe(false)
        }
      }
    )

    it('has a case for every channel', () => {
      expect(CASES.map(([channel]) => channel).sort()).toEqual([
        ...RUST_STEAMBRIDGE_CHANNELS
      ])
    })
  })

  // 95.1-14: the bridge bottle removal takes the one request object, opaque here and decoded strictly by the engine
  // (which has no bottle-name or path member). The tuple is arity-checked, nothing more.
  it('engine_bottle_remove_bridge takes exactly one request object', () => {
    const schema = rustInvokeArgs[RUST_ENGINE_BOTTLE_REMOVE_BRIDGE]
    expect(
      schema.safeParse([{ appId: '620', knownInstalls: [] }]).success
    ).toBe(true)
    expect(schema.safeParse([]).success).toBe(false)
    expect(schema.safeParse([{ appId: '620' }, {}]).success).toBe(false)
  })

  it.each([...RUST_INVOKE_CHANNELS])(
    'converts %s to JSON Schema',
    (channel) => {
      expect(() =>
        z.toJSONSchema(rustInvokeArgs[channel], { io: 'input' })
      ).not.toThrow()
    }
  )
})
